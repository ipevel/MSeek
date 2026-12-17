//go:build darwin || linux

package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"io/fs"
	"log/slog"
	"net"
	"os"
	"os/signal"
	"path/filepath"
	"syscall"

	"github.com/openweir/subconv/rules"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/crashlog"
	"github.com/ipevel/MSeek/core/internal/engine"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/peer"
	"github.com/ipevel/MSeek/core/internal/product"
	"github.com/ipevel/MSeek/core/internal/server"
)

var errRoot = errors.New("the development server must not run as root: it never creates a TUN or changes the network")

func run() error {
	socket := flag.String("socket", "", "run the development server on this socket path")
	home := flag.String("home", "", "mihomo home directory (default: the user config directory)")
	template := flag.Bool("routing-template", false, "fetch subconv's routing template for subscriptions without usable rules (D54); off, as the end-to-end tests expect")
	modes := registerModes(flag.CommandLine)
	flag.Parse()
	release, err := modes.selected(*socket != "", flag.Args())
	switch {
	case err != nil:
		return err
	case release != nil:
		return release()
	case *socket == "":
		return errors.New(noMode)
	}
	if err := refuseRoot(os.Geteuid()); err != nil {
		return err
	}
	if *home == "" {
		if *home, err = developmentHome(); err != nil {
			return err
		}
	}
	if closeCrashes, err := crashlog.Open(filepath.Join(*home, "crashes")); err != nil {
		slog.Warn("crash capture unavailable", "error", err)
	} else {
		defer closeCrashes()
	}
	core, err := newDevelopmentEngine(*home, *template)
	if err != nil {
		return err
	}
	defer core.Close()
	dispatcher := newDevelopmentDispatcher(core)
	defer dispatcher.Close()

	uid := uint32(os.Getuid())
	if err := removeStaleSocket(*socket); err != nil {
		return err
	}
	listener, err := net.Listen("unix", *socket)
	if err != nil {
		return err
	}
	if err := os.Chmod(*socket, 0o600); err != nil {
		listener.Close()
		return err
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	slog.Info("development control socket", "path", *socket, "uid", uid, "home", core.HomeDir())
	return server.Serve(ctx, listener, peer.UnixSocketVerifier(uid), dispatcher, slog.Default())
}

func developmentHome() (string, error) {
	config, err := os.UserConfigDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(config, product.DisplayName, "dev-core"), nil
}

func newDevelopmentEngine(home string, template bool) (*engine.Engine, error) {
	options := engine.Options{HomeDir: home, Tun: admission.TunNone}
	if template {
		options.TemplateHosts = rules.DefaultHosts()
	}
	return engine.New(options)
}

func newDevelopmentDispatcher(core *engine.Engine) *control.Dispatcher {
	return control.New(control.Options{
		Engine: core, HostMethods: true, Development: true, OnUnresponsive: operation.Terminate,
	})
}

func refuseRoot(euid int) error {
	if euid == 0 {
		return errRoot
	}
	return nil
}

func removeStaleSocket(path string) error {
	info, err := os.Lstat(path)
	if errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	if info.Mode().Type() != fs.ModeSocket {
		return fmt.Errorf("%s exists and is not a socket", path)
	}
	return os.Remove(path)
}
