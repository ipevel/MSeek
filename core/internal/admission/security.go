package admission

import (
	"fmt"
	"path/filepath"
)

var controllerKeys = []string{
	"external-controller",
	"external-controller-tls",
	"external-controller-unix",
	"external-controller-pipe",
	"external-doh-server",
	"secret",
	"external-ui",
	"external-ui-url",
	"external-ui-name",
}

func enforceSecurity(doc map[string]any) ([]meshRestriction, error) {
	for _, key := range controllerKeys {
		doc[key] = ""
	}
	section(doc, "profile")["store-selected"] = true
	doc["iptables"] = map[string]any{"enable": false}
	section(doc, "ntp")["write-to-system"] = false
	for _, key := range []string{"proxy-providers", "rule-providers"} {
		if err := checkProviderPaths(doc, key); err != nil {
			return nil, err
		}
	}
	return restrictMesh(doc)
}

func checkProviderPaths(doc map[string]any, key string) error {
	raw, ok := doc[key]
	if !ok || raw == nil {
		return nil
	}
	providers, ok := raw.(map[string]any)
	if !ok {
		return fmt.Errorf("%s must be a mapping", key)
	}
	for name, value := range providers {
		provider, ok := value.(map[string]any)
		if !ok {
			return fmt.Errorf("%s.%s must be a mapping", key, name)
		}
		rawPath, ok := provider["path"]
		if !ok || rawPath == nil {
			continue
		}
		path, ok := rawPath.(string)
		if !ok {
			return fmt.Errorf("%s.%s.path must be a string", key, name)
		}
		if path == "" {
			delete(provider, "path")
			continue
		}
		local, err := localPath(path)
		if err != nil {
			return fmt.Errorf("%s.%s.path: %w", key, name, err)
		}
		provider["path"] = local
	}
	return nil
}

func localPath(path string) (string, error) {
	cleaned := filepath.Clean(filepath.FromSlash(path))
	if !filepath.IsLocal(cleaned) {
		return "", fmt.Errorf("%q must stay inside the home directory", path)
	}
	return cleaned, nil
}
