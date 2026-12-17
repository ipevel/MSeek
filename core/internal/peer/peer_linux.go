package peer

import (
	"bytes"
	"errors"
	"fmt"
	"net"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"

	"golang.org/x/sys/unix"
)

const userHZ = 100

func LinuxClientVerifier(uiPath, servicePath string) Verifier {
	return clients{proc: "/proc", owner: 0, top: "/", ui: filepath.Clean(uiPath), service: filepath.Clean(servicePath)}.verify
}

type clients struct {
	proc            string
	owner           uint32
	top             string
	ui, service     string
	beforePeerPidfd bool
}

func (c clients) verify(conn net.Conn) (net.Conn, Identity, error) {
	unixConn, ok := conn.(*net.UnixConn)
	if !ok {
		return nil, Identity{}, errors.New("control connection is not a Unix socket")
	}
	raw, err := unixConn.SyscallConn()
	if err != nil {
		return nil, Identity{}, err
	}
	var credentials *unix.Ucred
	var credentialsErr error
	pidfd, pidfdErr := -1, error(unix.ENOPROTOOPT)
	if err := raw.Control(func(fd uintptr) {
		credentials, credentialsErr = unix.GetsockoptUcred(int(fd), unix.SOL_SOCKET, unix.SO_PEERCRED)
		if credentialsErr == nil && !c.beforePeerPidfd {
			pidfd, pidfdErr = unix.GetsockoptInt(int(fd), unix.SOL_SOCKET, unix.SO_PEERPIDFD)
		}
	}); err != nil {
		return nil, Identity{}, err
	}
	if credentialsErr != nil {
		return nil, Identity{}, fmt.Errorf("read socket peer credentials: %w", credentialsErr)
	}
	if credentials.Pid <= 0 {
		return nil, Identity{}, errors.New("socket peer runs where the service cannot see its process")
	}
	pid := int(credentials.Pid)
	if errors.Is(pidfdErr, unix.ENOPROTOOPT) {
		pidfd, pidfdErr = c.openBeforePeerPidfd(pid)
	}
	if pidfdErr != nil {
		return nil, Identity{}, fmt.Errorf("open socket peer process %d: %w", pid, pidfdErr)
	}
	identity, err := c.identify(credentials.Uid, pid)
	if err == nil && exited(pidfd) {
		err = fmt.Errorf("socket peer process %d exited while it was checked", pid)
	}
	if err != nil {
		unix.Close(pidfd)
		return nil, Identity{}, err
	}
	return &verifiedConn{Conn: conn, pidfd: pidfd}, identity, nil
}

func (c clients) openBeforePeerPidfd(pid int) (int, error) {
	began, err := bootTicks()
	if err != nil {
		return -1, err
	}
	pidfd, err := unix.PidfdOpen(pid, 0)
	if err != nil {
		return -1, err
	}
	started, err := c.startTime(pid)
	if err == nil && started > began {
		err = errors.New("the process started after the connection")
	}
	if err != nil {
		unix.Close(pidfd)
		return -1, err
	}
	return pidfd, nil
}

type process struct {
	pid        int
	executable string
	image      unix.Stat_t
	uid        uint32
}

func (c clients) identify(uid uint32, pid int) (Identity, error) {
	caller, err := c.read(pid)
	if err != nil {
		return Identity{}, err
	}
	return c.decide(uid, caller)
}

func (c clients) read(pid int) (process, error) {
	dir := filepath.Join(c.proc, strconv.Itoa(pid))
	exe := filepath.Join(dir, "exe")
	caller := process{pid: pid}
	var err error
	if caller.executable, err = os.Readlink(exe); err != nil {
		return process{}, fmt.Errorf("read socket peer executable: %w", err)
	}
	if err := unix.Stat(exe, &caller.image); err != nil {
		return process{}, fmt.Errorf("read socket peer executable: %w", err)
	}
	if caller.uid, err = effectiveUID(filepath.Join(dir, "status")); err != nil {
		return process{}, fmt.Errorf("read socket peer user: %w", err)
	}
	return caller, nil
}

func (c clients) decide(uid uint32, caller process) (Identity, error) {
	helper := false
	switch caller.executable {
	case c.ui:
	case c.service:
		helper = true
	default:
		return Identity{}, fmt.Errorf("socket peer %s is not the installed UI", caller.executable)
	}
	if err := c.installed(caller.executable, caller.image); err != nil {
		return Identity{}, err
	}
	switch {
	case caller.uid != uid:
		return Identity{}, fmt.Errorf("socket peer connected as uid %d and runs as %d now", uid, caller.uid)
	case helper && uid != 0:
		return Identity{}, errors.New("socket peer runs the service's executable, which connects only as root to take over")
	case !helper && uid == 0:
		return Identity{}, errors.New("socket peer runs the UI as root")
	}
	return Identity{
		UserID:        strconv.FormatUint(uint64(uid), 10),
		SessionID:     uid,
		ProcessID:     uint32(caller.pid),
		Administrator: helper,
	}, nil
}

func (c clients) installed(path string, image unix.Stat_t) error {
	var file unix.Stat_t
	if err := unix.Lstat(path, &file); err != nil {
		return fmt.Errorf("socket peer executable: %w", err)
	}
	if file.Mode&unix.S_IFMT != unix.S_IFREG || file.Dev != image.Dev || file.Ino != image.Ino {
		return fmt.Errorf("socket peer does not run the file at %s", path)
	}
	if err := c.ownerOnly(path, file); err != nil {
		return err
	}
	for dir := filepath.Dir(path); ; dir = filepath.Dir(dir) {
		var info unix.Stat_t
		if err := unix.Lstat(dir, &info); err != nil {
			return fmt.Errorf("socket peer executable: %w", err)
		}
		if info.Mode&unix.S_IFMT != unix.S_IFDIR {
			return fmt.Errorf("%s, above the socket peer's executable, is not a directory", dir)
		}
		if err := c.ownerOnly(dir, info); err != nil {
			return err
		}
		if dir == c.top || dir == filepath.Dir(dir) {
			return nil
		}
	}
}

func (c clients) ownerOnly(path string, info unix.Stat_t) error {
	if info.Uid != c.owner || info.Mode&(unix.S_IWGRP|unix.S_IWOTH) != 0 {
		return fmt.Errorf("others than uid %d may change %s", c.owner, path)
	}
	return nil
}

func effectiveUID(status string) (uint32, error) {
	content, err := os.ReadFile(status)
	if err != nil {
		return 0, err
	}
	for line := range strings.SplitSeq(string(content), "\n") {
		if ids, ok := strings.CutPrefix(line, "Uid:"); ok {
			fields := strings.Fields(ids)
			if len(fields) < 2 {
				break
			}
			uid, err := strconv.ParseUint(fields[1], 10, 32)
			return uint32(uid), err
		}
	}
	return 0, fmt.Errorf("%s has no Uid line", status)
}

func (c clients) startTime(pid int) (uint64, error) {
	stat, err := os.ReadFile(filepath.Join(c.proc, strconv.Itoa(pid), "stat"))
	if err != nil {
		return 0, err
	}
	end := bytes.LastIndexByte(stat, ')')
	if end < 0 {
		return 0, fmt.Errorf("unreadable stat for process %d", pid)
	}
	const startTime = 22 - 3
	fields := strings.Fields(string(stat[end+1:]))
	if len(fields) <= startTime {
		return 0, fmt.Errorf("unreadable stat for process %d", pid)
	}
	return strconv.ParseUint(fields[startTime], 10, 64)
}

func bootTicks() (uint64, error) {
	var now unix.Timespec
	if err := unix.ClockGettime(unix.CLOCK_BOOTTIME, &now); err != nil {
		return 0, err
	}
	return uint64(now.Nano()) / (1e9 / userHZ), nil
}

func exited(pidfd int) bool {
	for {
		ready, err := unix.Poll([]unix.PollFd{{Fd: int32(pidfd), Events: unix.POLLIN}}, 0)
		if errors.Is(err, unix.EINTR) {
			continue
		}
		return err != nil || ready != 0
	}
}

type verifiedConn struct {
	net.Conn
	once  sync.Once
	pidfd int
}

func (c *verifiedConn) Close() error {
	err := c.Conn.Close()
	c.once.Do(func() { unix.Close(c.pidfd) })
	return err
}
