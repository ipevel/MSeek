package vpngatetest

import (
	"bytes"
	"encoding/base64"
	"encoding/csv"
	"fmt"
	"strings"
)

func pemBlock(kind, seed string) string {
	body := base64.StdEncoding.EncodeToString([]byte(strings.Repeat(seed, 48)))
	var lines []string
	for len(body) > 64 {
		lines = append(lines, body[:64])
		body = body[64:]
	}
	lines = append(lines, body)
	return "-----BEGIN " + kind + "-----\n" + strings.Join(lines, "\n") + "\n-----END " + kind + "-----\n"
}

func Config(remote string, port int, extra ...string) string {
	lines := []string{
		"###############################################################################",
		"# OpenVPN 2.0 Sample Configuration File",
		"# for PacketiX VPN / SoftEther VPN Server",
		"dev tun",
		"proto tcp",
		fmt.Sprintf("remote %s %d", remote, port),
		";http-proxy-retry",
		";http-proxy [proxy server] [proxy port]",
		"cipher AES-128-CBC",
		"data-ciphers AES-128-CBC",
		"auth SHA1",
		"resolv-retry infinite",
		"nobind",
		"persist-key",
		"persist-tun",
		"client",
		"verb 3",
		"#auth-user-pass",
	}
	lines = append(lines, extra...)
	lines = append(lines,
		"<ca>", strings.TrimSpace(pemBlock("CERTIFICATE", "ca")), "</ca>",
		"",
		"<cert>", strings.TrimSpace(pemBlock("CERTIFICATE", "client")), "</cert>",
		"",
		"<key>", strings.TrimSpace(pemBlock("RSA PRIVATE KEY", "key")), "</key>",
	)
	return strings.Join(lines, "\r\n") + "\r\n"
}

type Server struct {
	Host     string
	IP       string
	Score    int64
	Country  string
	Operator string
	Message  string
	Config   string
}

func List(servers ...Server) []byte {
	var out bytes.Buffer
	out.WriteString("*vpn_servers\r\n")
	out.WriteString("#HostName,IP,Score,Ping,Speed,CountryLong,CountryShort,NumVpnSessions,Uptime,TotalUsers,TotalTraffic,LogType,Operator,Message,OpenVPN_ConfigData_Base64\r\n")
	rows := csv.NewWriter(&out)
	rows.UseCRLF = true
	for _, s := range servers {
		config := s.Config
		if config == "" {
			config = Config(s.IP, 443)
		}
		_ = rows.Write([]string{
			s.Host, s.IP, fmt.Sprint(s.Score), "12", "84012345", "Country " + s.Country, s.Country,
			"7", "123456789", "4567", "8901234567", "2weeks", s.Operator, s.Message,
			base64.StdEncoding.EncodeToString([]byte(config)),
		})
	}
	rows.Flush()
	out.WriteString("*\r\n")
	return out.Bytes()
}
