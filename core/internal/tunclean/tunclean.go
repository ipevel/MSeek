package tunclean

import (
	"fmt"
	"math"
	"strings"
)

const RuleSpan = 10

type Pins struct {
	Device    string
	Table     int
	RuleIndex int
}

func (p Pins) Validate() error {
	switch {
	case p.Device == "" || len(p.Device) > 15:
		return fmt.Errorf("TUN device %q: a Linux interface name has 1 to 15 bytes", p.Device)
	case p.Device == "." || p.Device == ".." || strings.HasPrefix(p.Device, "-") ||
		strings.ContainsAny(p.Device, "/:% \t\n\v\f\r"):
		return fmt.Errorf("TUN device %q is not a name for a Linux interface", p.Device)
	case p.Table <= 0 || p.Table >= 253 && p.Table <= 255 || int64(p.Table) > math.MaxUint32:
		return fmt.Errorf("route table %d is the kernel's or none", p.Table)
	case p.RuleIndex <= 0 || p.RuleIndex+RuleSpan >= 32766:
		return fmt.Errorf("rule index %d: its rules must come after 0 and before main (32766)", p.RuleIndex)
	}
	return nil
}

func (p Pins) HoldsRule(priority int) bool {
	return priority >= p.RuleIndex && priority <= p.RuleIndex+RuleSpan
}
