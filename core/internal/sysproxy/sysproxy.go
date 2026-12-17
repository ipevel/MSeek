package sysproxy

import (
	"errors"
	"net"
	"strconv"
)

var ErrUnsupportedDesktop = errors.New("the desktop keeps no proxy settings MSeek can set; only GNOME's and KDE's are supported")

const (
	Direct       = 1
	Proxy        = 2
	AutoProxyURL = 4
	AutoDetect   = 8
)

type Settings struct {
	Flags         uint32   `json:"flags"`
	Server        string   `json:"server"`
	Bypass        string   `json:"bypass"`
	AutoConfigURL string   `json:"autoconfig_url"`
	Desktop       *Desktop `json:"desktop,omitempty"`
}

type Desktop struct {
	GNOME map[string]string `json:"gnome"`
	KDE   map[string]string `json:"kde"`
}

const Bypass = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;" +
	"172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;" +
	"172.31.*;192.168.*;<local>"

func Core(port uint16) Settings {
	return Settings{
		Flags:  Direct | Proxy,
		Server: net.JoinHostPort("127.0.0.1", strconv.Itoa(int(port))),
		Bypass: Bypass,
	}
}

func Ours(settings Settings) bool {
	settings.Desktop = nil
	host, port, err := net.SplitHostPort(settings.Server)
	if err != nil || host != "127.0.0.1" {
		return false
	}
	number, err := strconv.ParseUint(port, 10, 16)
	return err == nil && number != 0 && settings == Core(uint16(number))
}

func Owned(settings Settings) Settings {
	if Ours(settings) {
		return Settings{Flags: Direct}
	}
	return settings
}
