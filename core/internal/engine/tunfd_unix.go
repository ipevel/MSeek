//go:build darwin || linux

package engine

import (
	"fmt"

	LC "github.com/metacubex/mihomo/listener/config"
	"golang.org/x/sys/unix"
)

type hostTUN struct {
	fd   int
	name string
	dup  int
}

func newHostTUN(fd int) (*hostTUN, error) {
	name, err := tunName(fd)
	if err != nil {
		return nil, fmt.Errorf("descriptor %d is not a TUN: %w", fd, err)
	}
	return &hostTUN{fd: fd, name: name}, nil
}

func (h *hostTUN) prepare(tun *LC.Tun, running LC.Tun) error {
	if h.dup != 0 && running.Enable && running.FileDescriptor == h.dup {
		candidate := *tun
		candidate.FileDescriptor = h.dup
		candidate.Sort()
		if candidate.Equal(running) {
			tun.FileDescriptor = h.dup
			return nil
		}
	}
	dup, err := unix.FcntlInt(uintptr(h.fd), unix.F_DUPFD_CLOEXEC, 3)
	if err != nil {
		return fmt.Errorf("duplicate the TUN descriptor: %w", err)
	}
	if err := unix.SetNonblock(dup, true); err != nil {
		_ = unix.Close(dup)
		return fmt.Errorf("make the TUN descriptor non-blocking: %w", err)
	}
	h.dup = dup
	tun.FileDescriptor = dup
	return nil
}

func (h *hostTUN) settle(running LC.Tun) {
	if h.dup == 0 || (running.Enable && running.FileDescriptor == h.dup) {
		return
	}
	if name, err := tunName(h.dup); err == nil && name == h.name {
		_ = unix.Close(h.dup)
	}
	h.dup = 0
}
