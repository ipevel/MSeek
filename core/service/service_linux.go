package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"log/slog"
	"net"
	"os"
	"os/signal"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"

	"github.com/openweir/subconv/rules"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/crashlog"
	"github.com/ipevel/MSeek/core/internal/engine"
	"github.com/ipevel/MSeek/core/internal/logind"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/owner"
	"github.com/ipevel/MSeek/core/internal/peer"
	"github.com/ipevel/MSeek/core/internal/product"
	"github.com/ipevel/MSeek/core/internal/server"
	"github.com/ipevel/MSeek/core/internal/tunclean"
)

const noMode = "-system or -socket is required: -system runs the service under systemd, -socket the development server"

const (
	restartDelay = 200 * time.Millisecond
)

var errNewOwner = errors.New("the service has a new owner")

var pins = tunclean.Pins{Device: product.LinuxTunDevice, Table: product.LinuxRouteTable, RuleIndex: product.LinuxRuleIndex}

type releaseModes struct {
	system, foreground, cleanup, takeOver, installUpdate *bool
}

func registerModes(flags *flag.FlagSet) releaseModes {
	return releaseModes{
		system: flags.Bool("system", false, "run as the systemd service, as root, on the socket systemd passes"),
		foreground: flags.Bool("foreground", false,
			"with -system: listen on the socket itself instead of systemd's, from a root terminal once the units are stopped"),
		cleanup: flags.Bool("cleanup", false, "remove the routing rules, route table and DNS settings a TUN left behind; systemd runs this before and after the service"),
		takeOver: flags.Bool("take-over", false,
			"stop another user's tunnel so that the administrator's UI can claim it; the UI runs this through pkexec"),
		installUpdate: flags.Bool("install-update", false,
			"install the package given as <package> <SHA256SUMS> <SHA256SUMS.sig> once they check out; the UI runs this through pkexec"),
	}
}

func (m releaseModes) selected(development bool, args []string) (func() error, error) {
	chosen := 0
	for _, on := range []bool{development, *m.system, *m.cleanup, *m.takeOver, *m.installUpdate} {
		if on {
			chosen++
		}
	}
	switch {
	case chosen > 1:
		return nil, errors.New("-socket, -system, -cleanup, -take-over and -install-update exclude one another")
	case *m.foreground && !*m.system:
		return nil, errors.New("-foreground goes with -system")
	case *m.installUpdate && len(args) != 3:
		return nil, errors.New("-install-update takes <package> <SHA256SUMS> <SHA256SUMS.sig>")
	case *m.system:
		foreground := *m.foreground
		return func() error { return runSystem(foreground) }, nil
	case *m.cleanup:
		return cleanUp, nil
	case *m.takeOver:
		return takeOverAsRoot, nil
	case *m.installUpdate:
		return func() error { return installUpdate(args[0], args[1], args[2]) }, nil
	}
	return nil, nil
}

func requireRoot(mode string, euid int) error {
	if euid != 0 {
		return fmt.Errorf("%s runs as root", mode)
	}
	return nil
}

func runSystem(foreground bool) error {
	if err := requireRoot("-system", os.Geteuid()); err != nil {
		return err
	}
	logger := slog.New(slog.NewTextHandler(os.Stderr, nil))
	slog.SetDefault(logger)
	notifySocket := os.Getenv("NOTIFY_SOCKET")
	os.Unsetenv("NOTIFY_SOCKET")
	var listener net.Listener
	var err error
	if foreground {
		listener, err = listenItself(product.LinuxSocket, procNetUnix)
	} else {
		listener, err = systemdListener()
	}
	if err != nil {
		return err
	}
	defer listener.Close()
	base, cancel := context.WithCancelCause(context.Background())
	defer cancel(nil)
	ctx, stop := signal.NotifyContext(base, os.Interrupt, syscall.SIGTERM)
	defer stop()
	restart := func() { time.AfterFunc(restartDelay, func() { cancel(errNewOwner) }) }
	root, err := stateRoot(os.Getenv("STATE_DIRECTORY"))
	if err != nil {
		return err
	}
	err = serveSystem(ctx, listener, logger, system{
		root:     root,
		platform: owner.Linux(restart),
		verify:   peer.LinuxClientVerifier(product.LinuxUIPath, product.LinuxServicePath),
		watch:    logind.Watch,
		ready:    func() error { return notify(notifySocket, "READY=1") },
	})
	if errors.Is(context.Cause(base), errNewOwner) {
		if foreground {
			logger.Warn("the service has a new owner; start it again to serve them")
		} else {
			logger.Info("the service has a new owner; systemd starts it again")
		}
	}
	return err
}

type system struct {
	root     string
	platform owner.Platform
	verify   peer.Verifier
	watch    func(ctx context.Context, onUser func(uid uint32, signedIn bool), onSleep func(sleeping bool)) (logind.Inhibitor, error)
	ready    func() error
}

func serveSystem(ctx context.Context, listener net.Listener, logger *slog.Logger, machine system) error {
	silenceMihomo()
	executable, err := os.Executable()
	if err != nil {
		return err
	}
	directory := filepath.Dir(executable)
	host, home, err := owner.Open(ctx, machine.root, machine.platform, logger)
	if err != nil {
		logger.Error("open the owner's home", "error", err)
		return err
	}
	crashHome := home
	if crashHome == "" {
		crashHome = machine.root
	}
	if closeCrashes, err := crashlog.Open(filepath.Join(crashHome, "crashes")); err != nil {
		logger.Warn("crash capture unavailable", "error", err)
	} else {
		defer closeCrashes()
	}
	if err := loadNativeRuntime(directory); err != nil {
		logger.Warn("Naive native runtime unavailable", "error", err)
	}
	var core control.Engine
	if home != "" {
		opened, err := engine.New(engine.Options{
			HomeDir: home, Tun: admission.TunOwned, TemplateHosts: rules.DefaultHosts(), Pins: pins,
		})
		if err != nil {
			logger.Error("open the engine", "home", home, "error", err)
			return err
		}
		defer opened.Close()
		core = opened
	}
	dispatcher := control.New(control.Options{Engine: core, HostMethods: true, Host: host, OnUnresponsive: operation.Terminate})
	defer dispatcher.Close()
	defer host.Close()
	host.Attach(dispatcher)
	if watch, err := machine.watch(ctx, host.SessionChanged, host.Sleep); err != nil {
		logger.Warn("logind unavailable: sign-ins, sign-outs, sleep and wake go unnoticed", "error", err)
	} else {
		defer watch.Close()
	}
	if err := machine.ready(); err != nil {
		return fmt.Errorf("tell systemd the service is ready: %w", err)
	}
	logger.Info("service started", "version", product.Version, "core", engine.Version(), "owned", home != "")
	return server.Serve(ctx, listener, machine.verify, dispatcher, logger)
}

func stateRoot(stateDirectory string) (string, error) {
	if stateDirectory == "" {
		return product.LinuxStateDir, nil
	}
	first, _, _ := strings.Cut(stateDirectory, ":")
	if !filepath.IsAbs(first) {
		return "", fmt.Errorf("STATE_DIRECTORY %q is not an absolute path", stateDirectory)
	}
	return filepath.Clean(first), nil
}

func cleanUp() error {
	if err := requireRoot("-cleanup", os.Geteuid()); err != nil {
		return err
	}
	if err := tunclean.Clean(pins); err != nil {
		return fmt.Errorf("-cleanup: %w", err)
	}
	return nil
}

func takeOverAsRoot() error {
	if err := requireRoot("-take-over", os.Geteuid()); err != nil {
		return err
	}
	if err := ranByPkexec("-take-over", os.Getenv("PKEXEC_UID")); err != nil {
		return err
	}
	return takeOver(product.LinuxSocket)
}

func ranByPkexec(mode, pkexecUID string) error {
	if _, err := strconv.ParseUint(pkexecUID, 10, 32); err != nil {
		return fmt.Errorf("%s runs through pkexec, which sets PKEXEC_UID", mode)
	}
	return nil
}

func takeOver(socket string) error {
	conn, err := net.DialTimeout("unix", socket, takeOverWait)
	if err != nil {
		return err
	}
	defer conn.Close()
	return requestTakeOver(conn)
}
