package admission

import (
	"errors"
	"fmt"

	LC "github.com/metacubex/mihomo/listener/config"

	"github.com/ipevel/MSeek/core/internal/tunclean"
)

var unpinnedTunKeys = []string{
	"include-uid",
	"include-uid-range",
	"exclude-uid",
	"exclude-uid-range",
	"include-android-user",
	"include-package",
	"exclude-package",
	"include-interface",
	"exclude-interface",
	"route-address-set",
	"route-exclude-address-set",
	"auto-redirect-input-mark",
	"auto-redirect-output-mark",
	"auto-redirect-iproute2-fallback-rule-index",
}

func pinned(pins tunclean.Pins) bool {
	return pins != tunclean.Pins{}
}

func pinTun(doc map[string]any, tun map[string]any, pins tunclean.Pins) {
	tun["device"] = pins.Device
	tun["iproute2-table-index"] = pins.Table
	tun["iproute2-rule-index"] = pins.RuleIndex
	for _, key := range unpinnedTunKeys {
		delete(tun, key)
	}
	doc["redir-port"] = 0
	doc["tproxy-port"] = 0
}

func verifyPins(tun LC.Tun, redirPort, tproxyPort int, pins tunclean.Pins) error {
	if tun.Device != pins.Device || tun.IPRoute2TableIndex != pins.Table || tun.IPRoute2RuleIndex != pins.RuleIndex {
		return fmt.Errorf("the TUN is %q with table %d and rules from %d, want %q, %d and %d",
			tun.Device, tun.IPRoute2TableIndex, tun.IPRoute2RuleIndex, pins.Device, pins.Table, pins.RuleIndex)
	}
	for _, option := range []struct {
		key string
		set bool
	}{
		{"include-uid", len(tun.IncludeUID) != 0},
		{"include-uid-range", len(tun.IncludeUIDRange) != 0},
		{"exclude-uid", len(tun.ExcludeUID) != 0},
		{"exclude-uid-range", len(tun.ExcludeUIDRange) != 0},
		{"include-android-user", len(tun.IncludeAndroidUser) != 0},
		{"include-package", len(tun.IncludePackage) != 0},
		{"exclude-package", len(tun.ExcludePackage) != 0},
		{"include-interface", len(tun.IncludeInterface) != 0},
		{"exclude-interface", len(tun.ExcludeInterface) != 0},
		{"route-address-set", len(tun.RouteAddressSet) != 0},
		{"route-exclude-address-set", len(tun.RouteExcludeAddressSet) != 0},
		{"auto-redirect", tun.AutoRedirect},
		{"auto-redirect-input-mark", tun.AutoRedirectInputMark != 0},
		{"auto-redirect-output-mark", tun.AutoRedirectOutputMark != 0},
		{"auto-redirect-iproute2-fallback-rule-index", tun.AutoRedirectIPRoute2FallbackRuleIndex != 0},
	} {
		if option.set {
			return fmt.Errorf("tun.%s survived the pins", option.key)
		}
	}
	if redirPort != 0 || tproxyPort != 0 {
		return errors.New("redir-port or tproxy-port survived the pins")
	}
	return nil
}
