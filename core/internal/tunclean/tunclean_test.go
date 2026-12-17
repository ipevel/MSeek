package tunclean

import (
	"testing"

	"github.com/ipevel/MSeek/core/internal/product"
)

func TestTheProductPinsAreValid(t *testing.T) {
	pins := Pins{Device: product.LinuxTunDevice, Table: product.LinuxRouteTable, RuleIndex: product.LinuxRuleIndex}
	if err := pins.Validate(); err != nil {
		t.Fatal(err)
	}
}

func TestPinsRefuseTheKernelsTablesAndRules(t *testing.T) {
	valid := Pins{Device: "mseek0", Table: 7735, RuleIndex: 7735}
	for name, pins := range map[string]Pins{
		"no device":       {Table: 7735, RuleIndex: 7735},
		"long device":     {Device: "mseek01234567890", Table: 7735, RuleIndex: 7735},
		"random table":    {Device: "mseek0", RuleIndex: 7735},
		"main table":      {Device: "mseek0", Table: 254, RuleIndex: 7735},
		"local rule":      {Device: "mseek0", Table: 7735},
		"rules over main": {Device: "mseek0", Table: 7735, RuleIndex: 32760},
		"negative rule":   {Device: "mseek0", Table: 7735, RuleIndex: -1},
	} {
		if pins.Validate() == nil {
			t.Errorf("%s: %+v passed", name, pins)
		}
	}
	if err := valid.Validate(); err != nil {
		t.Fatal(err)
	}
}

func TestPinsRefuseWhatIsNoInterfaceName(t *testing.T) {
	for _, device := range []string{".", "..", "tun/0", "tun:0", "tun 0", "tun\t0", "tun%d", "-h", "--help"} {
		if (Pins{Device: device, Table: 7735, RuleIndex: 7735}).Validate() == nil {
			t.Errorf("device %q passed", device)
		}
	}
	for _, device := range []string{"mseek0", "a", "tun-0", "tun_0", "tun.0", "fifteen-bytes-x"} {
		if err := (Pins{Device: device, Table: 7735, RuleIndex: 7735}).Validate(); err != nil {
			t.Errorf("device %q: %v", device, err)
		}
	}
}

func TestPinsHoldTheElevenRulesFromTheIndex(t *testing.T) {
	pins := Pins{Device: "mseek0", Table: 7735, RuleIndex: 7735}
	held := 0
	for priority := 0; priority <= 32767; priority++ {
		if pins.HoldsRule(priority) {
			held++
		}
	}
	if held != RuleSpan+1 {
		t.Fatalf("the pins hold %d priorities, want %d", held, RuleSpan+1)
	}
	for priority, want := range map[int]bool{7734: false, 7735: true, 7740: true, 7745: true, 7746: false, 0: false, 32766: false} {
		if pins.HoldsRule(priority) != want {
			t.Errorf("HoldsRule(%d) = %v", priority, !want)
		}
	}
	last := Pins{Device: "mseek0", Table: 7735, RuleIndex: 32766 - RuleSpan - 1}
	if err := last.Validate(); err != nil || last.HoldsRule(32766) || !last.HoldsRule(32765) {
		t.Fatalf("%+v: %v", last, err)
	}
	if (Pins{Device: "mseek0", Table: 7735, RuleIndex: 32766 - RuleSpan}).Validate() == nil {
		t.Fatal("pins whose last rule is main's passed")
	}
}
