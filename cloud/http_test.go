package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/base64"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func TestStrictJSON(t *testing.T) {
	for _, test := range []struct {
		name, body string
		limit      int64
		want       error
	}{
		{"valid", `{"count":0,"ready":false}`, 100, nil},
		{"duplicate", `{"count":0,"co\u0075nt":1,"ready":false}`, 100, errInvalid},
		{"wrong case", `{"Count":0,"ready":false}`, 100, errInvalid},
		{"unknown", `{"count":0,"ready":false,"extra":1}`, 100, errInvalid},
		{"missing", `{"count":0}`, 100, errInvalid},
		{"null", `{"count":null,"ready":false}`, 100, errInvalid},
		{"decimal", `{"count":0.0,"ready":false}`, 100, errInvalid},
		{"second value", `{"count":0,"ready":false}{}`, 100, errInvalid},
		{"open object", `{"count":0,"ready":false`, 100, errInvalid},
		{"streaming over limit", `{"count":0,"ready":false} `, 25 - 1, errTooLarge},
	} {
		t.Run(test.name, func(t *testing.T) {
			req := httptest.NewRequest(http.MethodPost, "/", strings.NewReader(test.body))
			req.ContentLength = -1
			req.Header.Set("Content-Type", "application/json")
			var count int
			var ready bool
			err := readJSON(httptest.NewRecorder(), req, test.limit, map[string]any{"count": &count, "ready": &ready})
			if err != test.want {
				t.Fatalf("got %v, want %v", err, test.want)
			}
		})
	}
}

func TestCanonicalBase64(t *testing.T) {
	for _, test := range []struct {
		input string
		want  error
	}{
		{"YQ==", nil},
		{"YR==", errInvalid},
		{"YQ", errInvalid},
		{"YQ\n=", errInvalid},
		{"YWJj", errTooLarge},
		{"YWJjYQ==", errTooLarge},
	} {
		_, err := decodeOpaque(test.input, 1)
		if err != test.want {
			t.Errorf("input %q got %v, want %v", test.input, err, test.want)
		}
	}
	label := bytes.Repeat([]byte{0xff}, maxLabel)
	decoded, err := decodeOpaque(base64.StdEncoding.EncodeToString(label), maxLabel)
	if err != nil || !bytes.Equal(decoded, label) {
		t.Fatal("maximum label failed to round trip")
	}
}

func TestBearerAuthentication(t *testing.T) {
	token := strings.Repeat("a0", 32)
	want := sha256.Sum256([]byte(token))
	hash, err := bearerHash([]string{"Bearer " + token})
	if err != nil || hash != want {
		t.Fatal("bearer token must be hashed as ASCII")
	}
	for _, headers := range [][]string{
		nil, {"Bearer " + strings.ToUpper(token)}, {"Bearer  " + token},
		{"Bearer " + token, "Bearer " + token}, {"Basic " + token},
	} {
		if _, err := bearerHash(headers); err != errUnauthorized {
			t.Fatal("expected invalid bearer credentials to fail")
		}
	}
}

func TestUnauthorizedResponse(t *testing.T) {
	svc := service{requests: make(chan struct{}, 1)}
	for _, route := range []string{"/v1/versions/1", "/v1/skills", "/v1/skill-requests", "/v1/skill-requests/1"} {
		resp := httptest.NewRecorder()
		req := httptest.NewRequest(http.MethodGet, route, nil)
		req.Header.Set("Origin", "https://example.test")
		svc.ServeHTTP(resp, req)
		if resp.Code != 401 || resp.Body.String() != "{\"error\":\"unauthorized\"}\n" ||
			resp.Header().Get("Cache-Control") != "no-store, private" ||
			resp.Header().Get("WWW-Authenticate") != "Bearer" ||
			resp.Header().Get("Access-Control-Allow-Origin") != "" {
			t.Fatalf("%s: unexpected response: %d %v %s", route, resp.Code, resp.Header(), resp.Body)
		}
	}
}

func TestSkillPayloadBoundaries(t *testing.T) {
	for _, test := range []struct {
		version     string
		size, limit int
		want        error
	}{
		{"1", reportLimit, reportLimit, nil},
		{"1", requestLimit + 1, requestLimit, errTooLarge},
		{"1", 39, reportLimit, errInvalid},
		{"0", 40, requestLimit, errInvalid},
	} {
		encoded := base64.StdEncoding.EncodeToString(make([]byte, test.size))
		body := `{"version":` + test.version + `,"payload":"` + encoded + `"}`
		req := httptest.NewRequest(http.MethodPost, "/v1/skills", strings.NewReader(body))
		req.Header.Set("Content-Type", "application/json")
		_, _, err := readSkillPayload(httptest.NewRecorder(), req, test.limit, map[string]any{})
		if err != test.want {
			t.Fatalf("version %s, size %d: got %v, want %v", test.version, test.size, err, test.want)
		}
	}
}
