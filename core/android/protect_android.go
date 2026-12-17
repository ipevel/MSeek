package main

// int protect_socket(int fd);
import "C"

import (
	"errors"
	"syscall"

	"github.com/metacubex/mihomo/component/dialer"
)

func init() {
	dialer.DefaultSocketHook = func(_, _ string, conn syscall.RawConn) error {
		protected := false
		if err := conn.Control(func(fd uintptr) { protected = C.protect_socket(C.int(fd)) != 0 }); err != nil {
			return err
		}
		if !protected {
			return errors.New("VpnService.protect failed")
		}
		return nil
	}
}
