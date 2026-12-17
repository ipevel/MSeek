//go:build windows

package sysproxy

import (
	"errors"
	"fmt"
	"runtime"
	"sync"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
)

var (
	wininet                     = windows.NewLazySystemDLL("wininet.dll")
	internetSetOption           = wininet.NewProc("InternetSetOptionW")
	internetQueryOption         = wininet.NewProc("InternetQueryOptionW")
	globalFree                  = windows.NewLazySystemDLL("kernel32.dll").NewProc("GlobalFree")
	regDisablePredefinedCacheEx = windows.NewLazySystemDLL("advapi32.dll").NewProc("RegDisablePredefinedCacheEx")
)

const (
	optionRefresh         = 37
	optionSettingsChanged = 39
	optionPerConnection   = 75

	perConnFlags         = 1
	perConnProxyServer   = 2
	perConnProxyBypass   = 3
	perConnAutoConfigURL = 4
)

type perConnOption struct {
	option uint32
	value  uint64
}

func (o *perConnOption) text() **uint16 { return (**uint16)(unsafe.Pointer(&o.value)) }

type perConnOptionList struct {
	size        uint32
	connection  *uint16
	count       uint32
	optionError uint32
	options     *perConnOption
}

func Read(session uint32) (Settings, error) {
	var settings Settings
	err := asUser(session, func() (err error) {
		settings, err = read()
		return err
	})
	return settings, err
}

func Write(session uint32, settings Settings) error {
	return asUser(session, func() error { return write(settings) })
}

var uncachePredefined = sync.OnceValue(func() error {
	if result, _, _ := regDisablePredefinedCacheEx.Call(); result != 0 {
		return syscall.Errno(result)
	}
	return nil
})

func asUser(session uint32, fn func() error) error {
	if err := uncachePredefined(); err != nil {
		return fmt.Errorf("disable the predefined registry cache: %w", err)
	}
	var primary windows.Token
	if err := windows.WTSQueryUserToken(session, &primary); err != nil {
		return fmt.Errorf("read the user token of session %d: %w", session, err)
	}
	defer primary.Close()
	var token windows.Token
	if err := windows.DuplicateTokenEx(primary, windows.TOKEN_QUERY|windows.TOKEN_IMPERSONATE, nil,
		windows.SecurityImpersonation, windows.TokenImpersonation, &token); err != nil {
		return fmt.Errorf("duplicate the user token: %w", err)
	}
	defer token.Close()
	done := make(chan error, 1)
	go func() {
		runtime.LockOSThread()
		if err := windows.SetThreadToken(nil, token); err != nil {
			runtime.UnlockOSThread()
			done <- fmt.Errorf("impersonate the user: %w", err)
			return
		}
		err := fn()
		if revert := windows.RevertToSelf(); revert != nil {
			done <- errors.Join(err, fmt.Errorf("stop impersonating the user: %w", revert))
			return
		}
		runtime.UnlockOSThread()
		done <- err
	}()
	return <-done
}

func read() (Settings, error) {
	options := []perConnOption{
		{option: perConnFlags},
		{option: perConnProxyServer},
		{option: perConnProxyBypass},
		{option: perConnAutoConfigURL},
	}
	list := perConnOptionList{count: uint32(len(options)), options: &options[0]}
	list.size = uint32(unsafe.Sizeof(list))
	size := list.size
	if result, _, err := internetQueryOption.Call(0, optionPerConnection,
		uintptr(unsafe.Pointer(&list)), uintptr(unsafe.Pointer(&size))); result == 0 {
		return Settings{}, fmt.Errorf("read the proxy settings: %w", err)
	}
	return Settings{
		Flags:         uint32(options[0].value),
		Server:        take(options[1].text()),
		Bypass:        take(options[2].text()),
		AutoConfigURL: take(options[3].text()),
	}, nil
}

func take(text **uint16) string {
	if *text == nil {
		return ""
	}
	defer globalFree.Call(uintptr(unsafe.Pointer(*text)))
	return windows.UTF16PtrToString(*text)
}

func write(settings Settings) error {
	var texts [3]*uint16
	for i, text := range []string{settings.Server, settings.Bypass, settings.AutoConfigURL} {
		var err error
		if texts[i], err = windows.UTF16PtrFromString(text); err != nil {
			return err
		}
	}
	options := []perConnOption{
		{option: perConnFlags, value: uint64(settings.Flags)},
		{option: perConnProxyServer},
		{option: perConnProxyBypass},
		{option: perConnAutoConfigURL},
	}
	for i, text := range texts {
		*options[i+1].text() = text
	}
	list := perConnOptionList{count: uint32(len(options)), options: &options[0]}
	list.size = uint32(unsafe.Sizeof(list))
	result, _, err := internetSetOption.Call(0, optionPerConnection, uintptr(unsafe.Pointer(&list)), uintptr(list.size))
	runtime.KeepAlive(texts)
	if result == 0 {
		return fmt.Errorf("write the proxy settings: %w", err)
	}
	for _, option := range []uintptr{optionSettingsChanged, optionRefresh} {
		if result, _, err := internetSetOption.Call(0, option, 0, 0); result == 0 {
			return fmt.Errorf("announce the proxy settings: %w", err)
		}
	}
	return nil
}
