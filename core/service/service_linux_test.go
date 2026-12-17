package main

import (
	"context"
	"errors"
	"flag"
	"io"
	"log/slog"
	"net"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/frame"
	"github.com/ipevel/MSeek/core/internal/logind"
	"github.com/ipevel/MSeek/core/internal/owner"
	"github.com/ipevel/MSeek/core/internal/peer"
	"github.com/ipevel/MSeek/core/internal/product"
)

func modesFor(t *testing.T, args ...string) (func() error, error) {
	t.Helper()
	flags := flag.NewFlagSet("mseek-service", flag.ContinueOnError)
	flags.SetOutput(io.Discard)
	socket := flags.String("socket", "", "")
	modes := registerModes(flags)
	if err := flags.Parse(args); err != nil {
		t.Fatal(err)
	}
	return modes.selected(*socket != "", flags.Args())
}

func TestTheDevelopmentServerKeepsItsFlags(t *testing.T) {
	for _, args := range [][]string{{"-socket", "/tmp/dev.sock"}, {}} {
		if release, err := modesFor(t, args...); release != nil || err != nil {
			t.Fatalf("%q: a release mode (%v)", args, err)
		}
	}
}

func TestTheReleaseModesAreSelected(t *testing.T) {
	for _, args := range [][]string{
		{"-system"},
		{"-system", "-foreground"},
		{"-cleanup"},
		{"-take-over"},
		{"-install-update", "mseek.deb", "SHA256SUMS", "SHA256SUMS.sig"},
	} {
		if release, err := modesFor(t, args...); err != nil || release == nil {
			t.Fatalf("%q: no release mode (%v)", args, err)
		}
	}
}

func TestTheModesExcludeOneAnother(t *testing.T) {
	for _, args := range [][]string{
		{"-socket", "/tmp/dev.sock", "-system"},
		{"-system", "-cleanup"},
		{"-take-over", "-install-update", "a", "b", "c"},
		{"-foreground"},
		{"-install-update", "mseek.deb"},
	} {
		if _, err := modesFor(t, args...); err == nil {
			t.Errorf("%q: accepted", args)
		}
	}
}

func TestTheReleaseModesRunAsRoot(t *testing.T) {
	if err := requireRoot("-system", 1000); err == nil || !strings.Contains(err.Error(), "-system") {
		t.Fatalf("requireRoot(1000) = %v", err)
	}
	if err := requireRoot("-system", 0); err != nil {
		t.Fatalf("requireRoot(0) = %v", err)
	}
}

func TestTheStateRootIsSystemds(t *testing.T) {
	for _, tc := range []struct{ variable, want string }{
		{"", product.LinuxStateDir},
		{"/var/lib/mseek", "/var/lib/mseek"},
		{"/var/lib/mseek/", "/var/lib/mseek"},
		{"/var/lib/mseek:/var/lib/other", "/var/lib/mseek"},
	} {
		if root, err := stateRoot(tc.variable); err != nil || root != tc.want {
			t.Errorf("stateRoot(%q) = %q, %v; want %q", tc.variable, root, err, tc.want)
		}
	}
	if root, err := stateRoot("mseek"); err == nil {
		t.Errorf("a relative STATE_DIRECTORY gave %q", root)
	}
}

func TestTheTakeOverHelperRunsThroughPkexec(t *testing.T) {
	for _, uid := range []string{"", "root", "-1"} {
		if err := ranByPkexec("-take-over", uid); err == nil {
			t.Errorf("PKEXEC_UID=%q accepted", uid)
		}
	}
	if err := ranByPkexec("-take-over", "1000"); err != nil {
		t.Fatal(err)
	}
}

func TestTheTakeOverHelperAsksTheService(t *testing.T) {
	socket := filepath.Join(shortDir(t), "control.sock")
	if err := takeOver(socket); err == nil {
		t.Fatal("took over with no service")
	}
	listener, err := net.Listen("unix", socket)
	if err != nil {
		t.Fatal(err)
	}
	defer listener.Close()
	for _, tc := range []struct {
		response *controlpb.Response
		fails    bool
	}{
		{response: failure(control.CodeServiceRestarting)},
		{response: failure(control.CodeOwnedByOtherUser), fails: true},
	} {
		served := make(chan *controlpb.Request, 1)
		go func() {
			defer close(served)
			conn, err := listener.Accept()
			if err != nil {
				t.Error(err)
				return
			}
			defer conn.Close()
			requests := answer(t, conn, tc.response)
			request := <-requests
			for range requests {
			}
			served <- request
		}()
		err := takeOver(socket)
		if request := <-served; !request.GetClaim().GetTakeOver() {
			t.Fatalf("request = %v", request)
		}
		if (err != nil) != tc.fails {
			t.Fatalf("answered %v: %v", tc.response, err)
		}
	}
}

type ownerless struct{ owner.Platform }

func (ownerless) SecureDir(dir, _ string) error { return os.MkdirAll(dir, 0o700) }

func fakeMachine(t *testing.T, ready func() error) (net.Listener, system) {
	t.Helper()
	dir := shortDir(t)
	listener, err := net.Listen("unix", filepath.Join(dir, "control.sock"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { listener.Close() })
	return listener, system{
		root:     filepath.Join(dir, "state"),
		platform: ownerless{},
		verify: func(conn net.Conn) (net.Conn, peer.Identity, error) {
			return conn, peer.Identity{UserID: "1000", SessionID: 1000, ProcessID: 4242}, nil
		},
		watch: func(context.Context, func(uint32, bool), func(bool)) (logind.Inhibitor, error) {
			return nil, errors.ErrUnsupported
		},
		ready: ready,
	}
}

func TestTheSystemServiceServesItsSocket(t *testing.T) {
	ready := make(chan struct{})
	listener, machine := fakeMachine(t, func() error { close(ready); return nil })
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	served := make(chan error, 1)
	go func() { served <- serveSystem(ctx, listener, slog.New(slog.DiscardHandler), machine) }()
	select {
	case <-ready:
	case err := <-served:
		t.Fatalf("the service ended before it was ready: %v", err)
	case <-time.After(30 * time.Second):
		t.Fatal("the service never became ready")
	}

	conn, err := net.Dial("unix", listener.Addr().String())
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	request, err := proto.Marshal(&controlpb.Request{ProtocolVersion: product.ProtocolVersion, Id: 1,
		Method: &controlpb.Request_GetInfo{GetInfo: &controlpb.GetInfoRequest{}}})
	if err != nil {
		t.Fatal(err)
	}
	if err := frame.Write(conn, frame.KindRequest, request); err != nil {
		t.Fatal(err)
	}
	payload, err := frame.Read(conn, frame.KindResponse)
	if err != nil {
		t.Fatal(err)
	}
	var response controlpb.Response
	if err := proto.Unmarshal(payload, &response); err != nil {
		t.Fatal(err)
	}
	info := response.GetGetInfo()
	if info.GetServiceVersion() != product.Version || info.GetOwnership() != controlpb.Ownership_OWNERSHIP_AVAILABLE {
		t.Fatalf("GetInfo = %v", &response)
	}
	if info, err := os.Stat(filepath.Join(machine.root, "crashes")); err != nil || !info.IsDir() {
		t.Fatalf("no crash directory in the state root: %v", err)
	}

	cancel()
	select {
	case err := <-served:
		if err != nil {
			t.Fatalf("stopped with %v", err)
		}
	case <-time.After(30 * time.Second):
		t.Fatal("the service did not stop")
	}
}

func TestTheSystemServiceEndsWhenSystemdCannotBeTold(t *testing.T) {
	refused := errors.New("refused")
	listener, machine := fakeMachine(t, func() error { return refused })
	if err := serveSystem(context.Background(), listener, slog.New(slog.DiscardHandler), machine); !errors.Is(err, refused) {
		t.Fatalf("serveSystem = %v", err)
	}
}
