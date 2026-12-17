package main

import (
	"context"
	"crypto/tls"
	"crypto/x509"
	"errors"
	"io"
	"log"
	"net"
	"net/http"
	"net/url"
	"os"
	"os/signal"
	"strconv"
	"strings"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"
)

func main() {
	if err := run(); err != nil {
		log.Print(err)
		os.Exit(1)
	}
}

func run() error {
	db, err := databaseConfig(os.Getenv("DATABASE_URL"), os.Getenv("DATABASE_CA_CERT"))
	if err != nil {
		return err
	}
	bootstraps, err := bootstrapConfig(os.Getenv("SOPS_BOOTSTRAPS"))
	if err != nil {
		return err
	}
	port := os.Getenv("PORT")
	if port == "" {
		port = "8080"
	}
	if number, err := strconv.ParseUint(port, 10, 16); err != nil || number == 0 {
		return errors.New("invalid PORT")
	}

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	startup, cancel := context.WithTimeout(ctx, 30*time.Second)
	defer cancel()
	pool, err := pgxpool.NewWithConfig(startup, db)
	if err != nil {
		return errors.New("database setup failed")
	}
	defer pool.Close()
	if err := checkSchema(startup, pool); err != nil {
		return errors.New("check the database schema and permissions")
	}
	cancel()

	var connections atomic.Int32
	server := &http.Server{
		Addr:              ":" + port,
		Handler:           &service{pool: pool, bootstraps: bootstraps, requests: make(chan struct{}, 8)},
		ReadHeaderTimeout: 5 * time.Second,
		ReadTimeout:       20 * time.Second,
		WriteTimeout:      35 * time.Second,
		IdleTimeout:       30 * time.Second,
		MaxHeaderBytes:    8 << 10,
		ErrorLog:          log.New(io.Discard, "", 0),
		ConnState: func(conn net.Conn, state http.ConnState) {
			switch state {
			case http.StateNew:
				if connections.Add(1) > 64 {
					_ = conn.Close()
				}
			case http.StateClosed, http.StateHijacked:
				connections.Add(-1)
			}
		},
	}
	stopped := make(chan error, 1)
	go func() { stopped <- server.ListenAndServe() }()
	select {
	case <-ctx.Done():
		shutdown, cancel := context.WithTimeout(context.Background(), 20*time.Second)
		defer cancel()
		if err := server.Shutdown(shutdown); err != nil {
			_ = server.Close()
			return errors.New("HTTP shutdown failed")
		}
	case err := <-stopped:
		if !errors.Is(err, http.ErrServerClosed) {
			return errors.New("HTTP listener failed")
		}
	}
	return nil
}

func databaseConfig(rawURL, pem string) (*pgxpool.Config, error) {
	invalid := errors.New("invalid DATABASE_URL")
	address, err := url.Parse(rawURL)
	if err != nil || (address.Scheme != "postgres" && address.Scheme != "postgresql") ||
		address.Hostname() == "" || strings.ContainsAny(address.Hostname(), ",/") ||
		address.Fragment != "" {
		return nil, invalid
	}
	query, err := url.ParseQuery(address.RawQuery)
	if err != nil || len(query["sslmode"]) > 1 {
		return nil, invalid
	}
	mode := query.Get("sslmode")
	switch mode {
	case "", "allow", "prefer", "require", "verify-ca", "verify-full":
	case "disable":
		if pem != "" {
			return nil, invalid
		}
	default:
		return nil, invalid
	}

	var tlsConfig *tls.Config
	if mode != "disable" {
		tlsConfig = &tls.Config{
			ServerName: address.Hostname(),
			MinVersion: tls.VersionTLS12,
		}
		if pem != "" {
			roots := x509.NewCertPool()
			if !roots.AppendCertsFromPEM([]byte(pem)) {
				return nil, errors.New("invalid DATABASE_CA_CERT")
			}
			tlsConfig.RootCAs = roots
		}
	}
	port := address.Port()
	if port == "" {
		port = "5432"
	}
	address.Host = net.JoinHostPort(address.Hostname(), port)
	address.RawQuery = "sslmode=disable&connect_timeout=5&passfile=/dev/null&target_session_attrs=any"
	cfg, err := pgxpool.ParseConfig(address.String())
	if err != nil {
		return nil, invalid
	}
	cfg.ConnConfig.TLSConfig = tlsConfig
	cfg.ConnConfig.Fallbacks = nil
	cfg.ConnConfig.SSLNegotiation = "postgres"
	cfg.ConnConfig.RuntimeParams = map[string]string{
		"search_path":                         "pg_catalog,public",
		"timezone":                            "UTC",
		"statement_timeout":                   "10000",
		"idle_in_transaction_session_timeout": "15000",
	}
	cfg.MaxConns = 8
	return cfg, nil
}
