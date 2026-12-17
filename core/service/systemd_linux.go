package main

import (
	"errors"
	"fmt"
	"io/fs"
	"net"
	"os"
	"path/filepath"
	"strconv"
	"strings"

	"github.com/ipevel/MSeek/core/internal/product"
)

const listenFDsStart = 3

const procNetUnix = "/proc/net/unix"

var errNotActivated = fmt.Errorf("systemd passed no socket: run %s.service, or -system -foreground from a root terminal",
	product.LinuxUnit)

func systemdListener() (net.Listener, error) {
	pid, fds := os.Getenv("LISTEN_PID"), os.Getenv("LISTEN_FDS")
	for _, name := range []string{"LISTEN_PID", "LISTEN_FDS", "LISTEN_FDNAMES"} {
		os.Unsetenv(name)
	}
	if err := passedSockets(pid, fds, os.Getpid()); err != nil {
		return nil, err
	}
	return listenerFrom(listenFDsStart)
}

func passedSockets(listenPID, listenFDs string, pid int) error {
	switch {
	case listenPID == "" && listenFDs == "":
		return errNotActivated
	case listenPID != strconv.Itoa(pid):
		return fmt.Errorf("LISTEN_PID is %q, not this process (%d)", listenPID, pid)
	case listenFDs != "1":
		return fmt.Errorf("LISTEN_FDS is %q: %s.socket passes one socket", listenFDs, product.LinuxUnit)
	}
	return nil
}

func listenerFrom(fd int) (net.Listener, error) {
	file := os.NewFile(uintptr(fd), "socket from systemd")
	defer file.Close()
	listener, err := net.FileListener(file)
	if err != nil {
		return nil, fmt.Errorf("the socket systemd passed: %w", err)
	}
	if _, ok := listener.(*net.UnixListener); !ok {
		listener.Close()
		return nil, fmt.Errorf("the socket systemd passed is %s, not a Unix socket", listener.Addr().Network())
	}
	return listener, nil
}

func listenItself(path, sockets string) (net.Listener, error) {
	dir := filepath.Dir(path)
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return nil, err
	}
	if info, err := os.Lstat(dir); err != nil {
		return nil, err
	} else if !info.IsDir() {
		return nil, fmt.Errorf("%s is not a directory", dir)
	}
	if err := os.Chmod(dir, 0o755); err != nil {
		return nil, err
	}
	switch listening, err := listenedOn(sockets, path); {
	case err != nil:
		return nil, err
	case listening:
		return nil, fmt.Errorf("something listens on %s: stop %s.socket and %s.service first", path,
			product.LinuxUnit, product.LinuxUnit)
	}
	if err := removeStaleSocket(path); err != nil {
		return nil, err
	}
	listener, err := net.Listen("unix", path)
	if err != nil {
		return nil, err
	}
	if err := os.Chmod(path, 0o666); err != nil {
		listener.Close()
		return nil, err
	}
	return listener, nil
}

func listenedOn(sockets, path string) (bool, error) {
	content, err := os.ReadFile(sockets)
	if errors.Is(err, fs.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	const acceptConnections = 0x10000
	for line := range strings.SplitSeq(string(content), "\n") {
		fields := strings.Fields(line)
		if len(fields) < 8 || strings.Join(fields[7:], " ") != path {
			continue
		}
		if flags, err := strconv.ParseUint(fields[3], 16, 32); err == nil && flags&acceptConnections != 0 {
			return true, nil
		}
	}
	return false, nil
}

func notify(socket, state string) error {
	if socket == "" {
		return nil
	}
	if !strings.HasPrefix(socket, "/") && !strings.HasPrefix(socket, "@") {
		return fmt.Errorf("NOTIFY_SOCKET %q is not a Unix socket", socket)
	}
	conn, err := net.DialUnix("unixgram", nil, &net.UnixAddr{Name: socket, Net: "unixgram"})
	if err != nil {
		return err
	}
	defer conn.Close()
	_, err = conn.Write([]byte(state))
	return err
}
