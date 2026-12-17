package admission

import (
	"bytes"
	"errors"
	"fmt"

	"github.com/metacubex/mihomo/common/yaml"
	C "github.com/metacubex/mihomo/constant"
	"github.com/openweir/subconv/rules"

	"github.com/ipevel/MSeek/core/internal/compose"
	"github.com/ipevel/MSeek/core/internal/tunclean"
)

var (
	ErrInvalidConfig = errors.New("invalid configuration")
	ErrUnsupported   = errors.New("not supported by this host")
)

type TunMode int

const (
	TunNone TunMode = iota
	TunOwned
	TunFD
)

func (m TunMode) String() string {
	switch m {
	case TunNone:
		return "no-tun"
	case TunOwned:
		return "owned-tun"
	case TunFD:
		return "fd"
	default:
		return fmt.Sprintf("TunMode(%d)", int(m))
	}
}

type Host struct {
	Tun                TunMode
	IncludeAllNetworks bool
	Warn               func(message string)
	Template           *rules.Client
	Pins               tunclean.Pins
}

type RunOptions struct {
	TUN       bool
	MixedPort uint16
	AllowLAN  bool
	Stack     string
}

type Profile struct {
	Config      []byte
	Composition *compose.Composition
	Overrides   [][]byte
	Options     RunOptions
}

type Prepared struct {
	Host      Host
	Options   RunOptions
	IPVersion C.DNSPrefer
	Document  map[string]any
	YAML      []byte
	Composed  *compose.Result
	Networks  []string
}

func Prepare(profile Profile, host Host) (*Prepared, error) {
	if profile.Options.TUN && host.Tun == TunNone {
		return nil, fmt.Errorf("%w: this host never creates a TUN", ErrUnsupported)
	}
	if host.Tun == TunOwned && pinned(host.Pins) {
		if err := host.Pins.Validate(); err != nil {
			return nil, fmt.Errorf("%w: %w", ErrUnsupported, err)
		}
	}
	doc, composed, base, err := document(profile, host)
	if err != nil {
		return nil, invalidConfig(err)
	}
	if composed != nil || base {
		compose.SniffFor(doc, host.Tun == TunFD || host.Tun == TunOwned && profile.Options.TUN)
	}
	if err := compose.ApplyOverrides(doc, profile.Overrides); err != nil {
		return nil, invalidConfig(err)
	}
	rawVersion, _ := doc["mseek-ip-version"].(string)
	delete(doc, "mseek-ip-version")
	var version C.DNSPrefer
	switch rawVersion {
	case "ipv4":
		version = C.IPv4Only
	case "ipv4-prefer":
		version = C.IPv4Prefer
	case "ipv6-prefer":
		version = C.IPv6Prefer
	}
	if version != C.DualStack {
		applyIPVersion(doc, version.String())
	}
	options := profile.Options
	switch host.Tun {
	case TunNone:
		options.TUN, options.AllowLAN = false, false
		err = patchNoTUN(doc, options)
	case TunOwned:
		err = patchOwnedTUN(doc, options, host.Pins)
	case TunFD:
		options.TUN = true
		err = patchFDTUN(doc, options, host)
	default:
		return nil, fmt.Errorf("%w: unknown TUN mode %v", ErrUnsupported, host.Tun)
	}
	if err == nil {
		err = dropSystemListeners(doc)
	}
	if err != nil {
		return nil, invalidConfig(err)
	}
	restricted, err := enforceSecurity(doc)
	if err != nil {
		return nil, invalidConfig(err)
	}
	raw, err := yaml.Marshal(doc)
	if err != nil {
		return nil, invalidConfig(err)
	}
	prepared := &Prepared{IPVersion: version, Host: host, Options: options, Document: doc, YAML: raw, Composed: composed}
	if composed != nil {
		prepared.Networks = []string{}
		for _, network := range profile.Composition.Mesh {
			prepared.Networks = append(prepared.Networks, network.GetId())
		}
		meshWarnings(composed.Report, restricted)
	}
	return prepared, nil
}

func invalidConfig(err error) error {
	return fmt.Errorf("%w: %w", ErrInvalidConfig, err)
}

func document(profile Profile, host Host) (doc map[string]any, composed *compose.Result, base bool, err error) {
	if profile.Composition == nil {
		read, err := decodeDocument(profile.Config, host.Template)
		if err != nil {
			return nil, nil, false, err
		}
		return read.Profile, nil, read.Base, nil
	}
	if composed, err = compose.Compose(*profile.Composition); err != nil {
		return nil, nil, false, err
	}
	return composed.Config, composed, false, nil
}

func decodeDocument(source []byte, template *rules.Client) (*compose.Normalized, error) {
	if len(bytes.TrimSpace(source)) == 0 {
		return nil, errors.New("the configuration is empty")
	}
	return compose.Normalize(source, template)
}
