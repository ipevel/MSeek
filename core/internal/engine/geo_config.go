package engine

import (
	"os"
	"regexp"
	"slices"
	"strings"
	"time"

	"github.com/metacubex/mihomo/common/orderedmap"
	"github.com/metacubex/mihomo/component/mmdb"
	"github.com/metacubex/mihomo/config"
	C "github.com/metacubex/mihomo/constant"

	"github.com/ipevel/MSeek/core/internal/geodata"
)

type geoFile struct {
	name, remote, path string
	modified           time.Time
}

var geoClause = regexp.MustCompile(`(?i)(?:^|\()\s*(?:SRC-)?(GEOSITE|GEOIP|IP-ASN)\s*[,:]\s*([^,():]*)`)

type geoFiles map[string]geoFile

func (files geoFiles) need(kind string, dat bool) bool {
	if file, ok := files[kind]; ok {
		return file.modified.IsZero()
	}
	var file geoFile
	switch kind {
	case "GEOSITE":
		file = geoFile{name: "GeoSite.dat", remote: "geosite.dat", path: C.Path.GeoSite()}
	case "GEOIP":
		if dat {
			file = geoFile{name: "GeoIP.dat", remote: "geoip.dat", path: C.Path.GeoIP()}
		} else {
			file = geoFile{name: "geoip.metadb", remote: "geoip.metadb", path: C.Path.MMDB()}
		}
	case "IP-ASN":
		file = geoFile{name: "ASN.mmdb", remote: "GeoLite2-ASN.mmdb", path: C.Path.ASN()}
	}
	if info, err := os.Stat(file.path); err == nil && info.Mode().IsRegular() && info.Size() > 0 && info.Size() <= geodata.MaxBytes {
		file.modified = info.ModTime()
	}
	files[kind] = file
	return file.modified.IsZero()
}

func (files geoFiles) deferGeo(raw *config.RawConfig) {
	raw.GeoAutoUpdate = false
	missing := func(kind string) bool { return files.need(kind, raw.GeodataMode) }
	deferRule := func(line string) bool {
		keyword, _, _ := strings.Cut(line, ",")
		switch strings.ToUpper(strings.TrimSpace(keyword)) {
		case "AND", "OR", "NOT", "SUB-RULE":
		default:
			line, _, _ = strings.Cut(line, "(")
		}
		skip := false
		for _, clause := range geoClause.FindAllStringSubmatch(line, -1) {
			kind := strings.ToUpper(clause[1])
			if kind == "GEOIP" && strings.EqualFold(strings.TrimSpace(clause[2]), "lan") && !strings.Contains(strings.ToLower(line), "geoip:lan,") {
				continue
			}
			if missing(kind) {
				skip = true
			}
		}
		return skip
	}
	raw.Rule = slices.DeleteFunc(raw.Rule, deferRule)
	for name, lines := range raw.SubRules {
		raw.SubRules[name] = slices.DeleteFunc(lines, deferRule)
	}
	for _, provider := range raw.RuleProvider {
		if provider["behavior"] == "classical" {
			if lines, ok := provider["payload"].([]any); ok {
				provider["payload"] = slices.DeleteFunc(lines, func(value any) bool { line, _ := value.(string); return deferRule(line) })
			}
		}
	}
	dns := &raw.DNS
	if dns.EnhancedMode == C.DNSFakeIP {
		dns.FakeIPFilter = slices.DeleteFunc(dns.FakeIPFilter, deferRule)
	}
	for _, policy := range []*orderedmap.OrderedMap[string, any]{dns.NameServerPolicy, dns.ProxyServerNameserverPolicy} {
		if policy == nil {
			continue
		}
		for pair := policy.Oldest(); pair != nil; {
			next := pair.Next()
			if strings.HasPrefix(strings.ToLower(pair.Key), "geosite:") && missing("GEOSITE") {
				policy.Delete(pair.Key)
			}
			pair = next
		}
	}
	if len(dns.Fallback) > 0 {
		filter := &dns.FallbackFilter
		if filter.GeoIP && !strings.EqualFold(filter.GeoIPCode, "lan") && missing("GEOIP") {
			filter.GeoIP = false
		}
		if len(filter.GeoSite) > 0 && missing("GEOSITE") {
			filter.GeoSite = nil
		}
	}
	sniff := &raw.Sniffer
	for _, list := range []*[]string{&sniff.ForceDomain, &sniff.SkipDomain, &sniff.SkipSrcAddress, &sniff.SkipDstAddress} {
		*list = slices.DeleteFunc(*list, deferRule)
	}
}

func (files geoFiles) markInvalid() bool {
	invalid := false
	for kind, file := range files {
		if file.modified.IsZero() {
			continue
		}
		switch file.name {
		case "GeoSite.dat", "GeoIP.dat":
			data, err := os.ReadFile(file.path)
			if err == nil && validateDAT(file.name, data) == nil {
				continue
			}
		default:
			if mmdb.Verify(file.path) {
				continue
			}
		}
		file.modified = time.Time{}
		files[kind] = file
		invalid = true
	}
	return invalid
}
