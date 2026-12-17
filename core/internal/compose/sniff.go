package compose

func SniffFor(config map[string]any, tun bool) {
	if !tun || !fakeIP(config) {
		return
	}
	sniffer, _ := config["sniffer"].(map[string]any)
	sniff, _ := sniffer["sniff"].(map[string]any)
	for _, protocol := range []string{"HTTP", "TLS"} {
		if settings, ok := sniff[protocol].(map[string]any); ok {
			settings["override-destination"] = false
		}
	}
}

func fakeIP(config map[string]any) bool {
	dns, _ := config["dns"].(map[string]any)
	return dns["enable"] == true && dns["enhanced-mode"] == "fake-ip"
}
