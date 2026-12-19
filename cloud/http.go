package main

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"io"
	"mime"
	"net/http"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

const (
	maxPayload = 6<<20 + 256
	maxLabel   = 512
	smallBody  = 4 << 10
)

type apiError struct {
	status int
	code   string
}

func (err *apiError) Error() string { return err.code }

var (
	errInvalid      = &apiError{400, "invalid"}
	errUnauthorized = &apiError{401, "unauthorized"}
	errForbidden    = &apiError{403, "forbidden"}
	errMissing      = &apiError{404, "not_found"}
	errMethod       = &apiError{405, "method_not_allowed"}
	errConflict     = &apiError{409, "conflict"}
	errStale        = &apiError{409, "stale_parent"}
	errTooLarge     = &apiError{413, "too_large"}
	errUnavailable  = &apiError{503, "unavailable"}
	errCapacity     = &apiError{507, "workspace_capacity"}
	errInternal     = &apiError{500, "internal"}
)

type service struct {
	pool       *pgxpool.Pool
	bootstraps map[string][32]byte
	requests   chan struct{}
}

type endpoint func(http.ResponseWriter, *http.Request, pgx.Tx, device) (any, error)

func (s *service) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Cache-Control", "no-store, private")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	select {
	case s.requests <- struct{}{}:
		defer func() { <-s.requests }()
	default:
		writeResult(w, nil, errUnavailable)
		return
	}
	ctx, cancel := context.WithTimeout(r.Context(), 15*time.Second)
	defer cancel()
	body, err := s.serve(w, r.WithContext(ctx))
	writeResult(w, body, err)
}

func writeResult(w http.ResponseWriter, body any, err error) {
	if err != nil {
		var failure *apiError
		switch {
		case errors.As(err, &failure):
		case errors.Is(err, context.DeadlineExceeded):
			failure = errUnavailable
		default:
			failure = errInternal
		}
		if failure == errUnauthorized {
			w.Header().Set("WWW-Authenticate", "Bearer")
		}
		w.WriteHeader(failure.status)
		body = struct {
			Error string `json:"error"`
		}{failure.code}
	}
	_ = json.NewEncoder(w).Encode(body)
}

func requireMethod(w http.ResponseWriter, method, allowed string) error {
	for candidate := range strings.SplitSeq(allowed, ", ") {
		if method == candidate {
			return nil
		}
	}
	w.Header().Set("Allow", allowed)
	return errMethod
}

func (s *service) serve(w http.ResponseWriter, r *http.Request) (any, error) {
	path := r.URL.Path
	if r.URL.RawPath != "" {
		return nil, errMissing
	}
	switch path {
	case "/healthz":
		if err := requireMethod(w, r.Method, http.MethodGet); err != nil {
			return nil, err
		}
		if r.URL.RawQuery != "" {
			return nil, errInvalid
		}
		ctx, cancel := context.WithTimeout(r.Context(), 2*time.Second)
		defer cancel()
		if err := s.pool.Ping(ctx); err != nil {
			return nil, errUnavailable
		}
		return struct{}{}, nil
	case "/v1/enroll", "/v1/open":
		if err := requireMethod(w, r.Method, http.MethodPost); err != nil {
			return nil, err
		}
		if r.URL.RawQuery != "" {
			return nil, errInvalid
		}
		if path == "/v1/open" {
			return s.openInvitation(w, r)
		}
		return s.enroll(w, r)
	}
	if !strings.HasPrefix(path, "/v1/") {
		return nil, errMissing
	}
	hash, err := bearerHash(r.Header.Values("Authorization"))
	if err != nil {
		return nil, err
	}
	opts := pgx.TxOptions{IsoLevel: pgx.RepeatableRead, AccessMode: pgx.ReadOnly}
	if r.Method == http.MethodPost || r.Method == http.MethodDelete {
		opts = pgx.TxOptions{IsoLevel: pgx.ReadCommitted}
	}
	ctx := r.Context()
	tx, err := s.pool.BeginTx(ctx, opts)
	if err != nil {
		return nil, errUnavailable
	}
	defer tx.Rollback(ctx)

	actor, err := authenticate(ctx, tx, hash)
	if err != nil {
		return nil, err
	}
	handler, methods := authorizedRoute(path, r.Method)
	if handler == nil {
		return nil, errMissing
	}
	if err := requireMethod(w, r.Method, methods); err != nil {
		return nil, err
	}
	if r.URL.RawQuery != "" && (path != "/v1/versions" || r.Method != http.MethodGet) {
		return nil, errInvalid
	}
	result, err := handler(w, r, tx, actor)
	if err != nil {
		return nil, err
	}
	if err := tx.Commit(ctx); err != nil {
		return nil, err
	}
	return result, nil
}

func authorizedRoute(path, method string) (endpoint, string) {
	switch {
	case path == "/v1/status":
		return status, http.MethodGet
	case path == "/v1/skills":
		return skillReports, "GET, POST, DELETE"
	case path == "/v1/skill-requests":
		return requestSkill, http.MethodPost
	case strings.HasPrefix(path, "/v1/skill-requests/"):
		return resolveSkillRequest, "POST, DELETE"
	case path == "/v1/invites":
		return createInvite, http.MethodPost
	case strings.HasPrefix(path, "/v1/invites/"):
		return cancelInvite, http.MethodDelete
	case strings.HasPrefix(path, "/v1/devices/"):
		return revokeDevice, http.MethodDelete
	case path == "/v1/versions":
		if method == http.MethodPost {
			return appendVersion, "GET, POST"
		}
		return listVersions, "GET, POST"
	case strings.HasPrefix(path, "/v1/versions/"):
		return getVersion, http.MethodGet
	default:
		return nil, ""
	}
}

func readJSON(w http.ResponseWriter, r *http.Request, maxBytes int64, fields map[string]any) error {
	media, _, err := mime.ParseMediaType(r.Header.Get("Content-Type"))
	if err != nil || media != "application/json" {
		return errInvalid
	}
	if r.ContentLength > maxBytes {
		return errTooLarge
	}
	body := http.MaxBytesReader(w, r.Body, maxBytes)
	defer body.Close()
	values, err := jsonObject(body, len(fields))
	if err != nil {
		var tooBig *http.MaxBytesError
		if errors.As(err, &tooBig) {
			return errTooLarge
		}
		return errInvalid
	}
	if len(values) != len(fields) {
		return errInvalid
	}
	for name, out := range fields {
		value, exists := values[name]
		if !exists || string(value) == "null" || json.Unmarshal(value, out) != nil {
			return errInvalid
		}
	}
	return nil
}

func jsonObject(body io.Reader, limit int) (map[string]json.RawMessage, error) {
	decoder := json.NewDecoder(body)
	first, err := decoder.Token()
	if err != nil {
		return nil, err
	}
	if first != json.Delim('{') {
		return nil, errInvalid
	}
	object := make(map[string]json.RawMessage)
	for decoder.More() {
		token, err := decoder.Token()
		if err != nil {
			return nil, err
		}
		key, ok := token.(string)
		if !ok || limit > 0 && len(object) >= limit {
			return nil, errInvalid
		}
		if _, exists := object[key]; exists {
			return nil, errInvalid
		}
		var value json.RawMessage
		if err := decoder.Decode(&value); err != nil {
			return nil, err
		}
		object[key] = value
	}
	last, err := decoder.Token()
	if err != nil {
		return nil, err
	}
	if last != json.Delim('}') {
		return nil, errInvalid
	}
	if _, err := decoder.Token(); err != io.EOF {
		if err != nil {
			return nil, err
		}
		return nil, errInvalid
	}
	return object, nil
}

func decodeOpaque(encoded string, limit int) ([]byte, error) {
	if len(encoded) > base64.StdEncoding.EncodedLen(limit) {
		return nil, errTooLarge
	}
	if strings.ContainsAny(encoded, "\r\n") {
		return nil, errInvalid
	}
	decoded, err := base64.StdEncoding.Strict().DecodeString(encoded)
	if err != nil {
		return nil, errInvalid
	}
	if len(decoded) > limit {
		return nil, errTooLarge
	}
	return decoded, nil
}

func positiveInteger(value string) (int64, error) {
	for i := range len(value) {
		if value[i] < '0' || value[i] > '9' {
			return 0, errInvalid
		}
	}
	number, err := strconv.ParseInt(value, 10, 64)
	if err != nil || number == 0 {
		return 0, errInvalid
	}
	return number, nil
}
