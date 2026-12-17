package peer

import (
	"crypto/x509"
	"encoding/asn1"
	"errors"
	"fmt"
	"slices"
)

type Signer struct {
	Name string
	EKU  string
}

func (s Signer) check(name string, certificate []byte) error {
	if name != s.Name {
		return fmt.Errorf("signed by %q, not %q", name, s.Name)
	}
	usages, err := extendedKeyUsages(certificate)
	if err != nil {
		return err
	}
	if !slices.Contains(usages, s.EKU) {
		return fmt.Errorf("signed by %q without the extended key usage %s", name, s.EKU)
	}
	return nil
}

var extendedKeyUsageExtension = asn1.ObjectIdentifier{2, 5, 29, 37}

func extendedKeyUsages(certificate []byte) ([]string, error) {
	parsed, err := x509.ParseCertificate(certificate)
	if err != nil {
		return nil, fmt.Errorf("read the signing certificate: %w", err)
	}
	for _, extension := range parsed.Extensions {
		if !extension.Id.Equal(extendedKeyUsageExtension) {
			continue
		}
		var identifiers []asn1.ObjectIdentifier
		if rest, err := asn1.Unmarshal(extension.Value, &identifiers); err != nil || len(rest) != 0 {
			return nil, errors.New("read the signing certificate's extended key usages")
		}
		usages := make([]string, len(identifiers))
		for i, identifier := range identifiers {
			usages[i] = identifier.String()
		}
		return usages, nil
	}
	return nil, nil
}
