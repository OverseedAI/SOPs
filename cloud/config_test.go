package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/pem"
	"math/big"
	"strings"
	"testing"
	"time"
)

func TestDatabaseTLS(t *testing.T) {
	const address = "postgresql://user:password@db.example.test:25060/pilot"
	config, err := databaseConfig(address+"?sslmode=prefer&host=wrong.example.test", "")
	if err != nil {
		t.Fatal(err)
	}
	tls := config.ConnConfig.TLSConfig
	if tls == nil || tls.ServerName != "db.example.test" || tls.InsecureSkipVerify || len(config.ConnConfig.Fallbacks) != 0 ||
		config.ConnConfig.Host != "db.example.test" || config.ConnConfig.Port != 25060 {
		t.Fatal("database connections must verify the URL's hostname without fallback")
	}
	config, err = databaseConfig(address+"?sslmode=disable", "")
	if err != nil || config.ConnConfig.TLSConfig != nil || len(config.ConnConfig.Fallbacks) != 0 {
		t.Fatal("explicit local configuration must allow a single plaintext connection target")
	}
	if _, err := databaseConfig(address+"?sslmode=disable", "invalid PEM"); err == nil {
		t.Fatal("a configured CA must forbid plaintext")
	}
	if _, err := databaseConfig(address, "invalid PEM"); err == nil {
		t.Fatal("a malformed CA must prevent startup")
	}
}

func TestDatabaseTrustsInMemoryCA(t *testing.T) {
	key := ed25519.NewKeyFromSeed(make([]byte, ed25519.SeedSize))
	clock := time.Unix(1770000000, 0)
	template := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "Example"},
		DNSNames: []string{"db.example.test"}, NotBefore: clock, NotAfter: clock.Add(time.Hour),
		BasicConstraintsValid: true, IsCA: true, KeyUsage: x509.KeyUsageCertSign,
	}
	der, err := x509.CreateCertificate(bytes.NewReader(nil), template, template, key.Public(), key)
	if err != nil {
		t.Fatal(err)
	}
	ca := string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: der}))
	config, err := databaseConfig("postgres://user@db.example.test/pilot?sslmode=require", ca)
	if err != nil {
		t.Fatal(err)
	}
	cert, err := x509.ParseCertificate(der)
	if err != nil {
		t.Fatal(err)
	}
	tls := config.ConnConfig.TLSConfig
	opts := x509.VerifyOptions{DNSName: tls.ServerName, Roots: tls.RootCAs, CurrentTime: clock}
	if tls.InsecureSkipVerify || tls.RootCAs == nil {
		t.Fatal("custom roots must preserve verification")
	}
	if _, err := cert.Verify(opts); err != nil {
		t.Fatal(err)
	}
	opts.DNSName = "wrong.example.test"
	if _, err := cert.Verify(opts); err == nil {
		t.Fatal("trusted cert must still match the hostname")
	}
}

func TestBootstrapConfigRejectsInvalidEntries(t *testing.T) {
	id := "01991234-abcd-4123-8123-0123456789ab"
	hash := strings.Repeat("a1", 32)
	valid := `"` + id + `":"` + hash + `"`
	for _, raw := range []string{
		`null`, `{` + valid + "," + valid + `}`, `{"` + strings.ToUpper(id) + `":"` + hash + `"}`,
		`{"` + id + `":"` + strings.ToUpper(hash) + `"}`,
	} {
		if _, err := bootstrapConfig(raw); err == nil {
			t.Fatal("bootstrap config accepted invalid entry")
		}
	}
	entries, err := bootstrapConfig("{" + valid + "}")
	if err != nil || entries[id][0] != 0xa1 {
		t.Fatal("bootstrap config did not decode the hash")
	}
}
