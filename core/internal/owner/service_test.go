package owner

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/engine"
	"github.com/ipevel/MSeek/core/internal/peer"
	"github.com/ipevel/MSeek/core/internal/sysproxy"
)

type machine struct {
	secured  map[string]string
	sessions map[uint32]string
	proxies  map[string]sysproxy.Settings
	restarts int
	logons   map[uint32]int64
	refused  map[string]error
	asked    func()
}

func newMachine() *machine {
	return &machine{secured: map[string]string{}, sessions: map[uint32]string{}, proxies: map[string]sysproxy.Settings{}}
}

func (m *machine) SecureDir(dir, reader string) error {
	m.secured[dir] = reader
	return os.MkdirAll(dir, 0o700)
}

func (m *machine) SessionUser(session uint32) (string, error) {
	if sid, ok := m.sessions[session]; ok {
		return sid, nil
	}
	return "", fmt.Errorf("no session %d", session)
}

func (m *machine) SessionLogonTime(session uint32) (int64, error) {
	if value, ok := m.logons[session]; ok {
		if value <= 0 {
			return 0, fmt.Errorf("unavailable logon time")
		}
		return value, nil
	}
	return int64(session) + 1000, nil
}

func (m *machine) SignedIn(sid string) []uint32 {
	var sessions []uint32
	for session, user := range m.sessions {
		if user == sid {
			sessions = append(sessions, session)
		}
	}
	slices.Sort(sessions)
	return sessions
}

func (m *machine) ReadProxy(session uint32) (sysproxy.Settings, error) {
	sid, err := m.SessionUser(session)
	return m.proxies[sid], err
}

func (m *machine) WriteProxy(session uint32, settings sysproxy.Settings) error {
	sid, err := m.SessionUser(session)
	if err == nil {
		m.proxies[sid] = settings
	}
	return err
}

func (m *machine) Restart() { m.restarts++ }

func (m *machine) NetworkReady() bool { return true }

func (m *machine) MayClaim(_ context.Context, caller peer.Identity) error {
	if m.asked != nil {
		m.asked()
	}
	return m.refused[caller.UserID]
}

type fakeCore struct {
	host          *Service
	running       bool
	resumed       []*controlpb.StartRequest
	stops         int
	stopErr       error
	resumeErr     error
	failedResumes int
}

func (c *fakeCore) Running() bool { return c.running }

func (c *fakeCore) stop() error {
	c.stops++
	if c.stopErr != nil {
		return c.stopErr
	}
	c.running = false
	return nil
}

func (c *fakeCore) Resume(start *controlpb.StartRequest) error {
	c.running = true
	c.resumed = append(c.resumed, start)
	return c.host.Applied(start, current)
}

func (c *fakeCore) Suspend() error {
	c.running = false
	return c.host.Suspended()
}

func (c *fakeCore) ResumeContext(ctx context.Context, start *controlpb.StartRequest) error {
	if err := ctx.Err(); err != nil {
		return err
	}
	if c.resumeErr != nil {
		c.failedResumes++
		return c.resumeErr
	}
	return c.Resume(start)
}

func (c *fakeCore) SuspendContext(ctx context.Context) error {
	if err := ctx.Err(); err != nil {
		return err
	}
	return c.Suspend()
}

func start(t *testing.T, root string, m *machine) (*Service, *fakeCore, string) {
	t.Helper()
	service, home, err := Open(context.Background(), root, m, slog.New(slog.NewTextHandler(io.Discard, nil)))
	if err != nil {
		t.Fatal(err)
	}
	core := &fakeCore{host: service}
	service.Attach(core)
	settle(t, service)
	return service, core, home
}

func settle(t *testing.T, s *Service) {
	t.Helper()
	eventually(t, func() bool { s.mu.Lock(); defer s.mu.Unlock(); return len(s.sessionJobs) == 0 })
}

func signIn(t *testing.T, s *Service, session uint32) {
	t.Helper()
	s.SessionChanged(session, true)
	settle(t, s)
}

func signOut(t *testing.T, s *Service, session uint32) {
	t.Helper()
	s.SessionChanged(session, false)
	settle(t, s)
}

func current() bool { return true }

func supersede() {}

func as(sid string, session uint32) peer.Identity {
	return peer.Identity{UserID: sid, SessionID: session}
}

func elevated(sid string, session uint32) peer.Identity {
	return peer.Identity{UserID: sid, SessionID: session, Administrator: true}
}

func profile(systemProxy bool) *controlpb.StartRequest {
	return &controlpb.StartRequest{
		Source:    &controlpb.StartRequest_ConfigYaml{ConfigYaml: "mixed-port: 7735\n"},
		Overrides: []string{"mode: rule\n"},
		Options:   &controlpb.RunOptions{SystemProxyEnabled: systemProxy, MixedPort: 7735, TunEnabled: true},
	}
}

func TestValidSID(t *testing.T) {
	for _, sid := range []string{"S-1-5-21-1004336348-1177238915-682003330-1001", "S-1-5-18", "S-1-5-32-544"} {
		if !ValidSID(sid) {
			t.Errorf("ValidSID(%q) = false", sid)
		}
	}
	for _, sid := range []string{"", "S-1-", "S-1-5-", "S-1-5--1", `S-1-5-21\..\x`, "S-1-5-21/1", "s-1-5-18", "S-1-5-18 ", "S-1-99999999999"} {
		if ValidSID(sid) {
			t.Errorf("ValidSID(%q) = true", sid)
		}
	}
}

func TestValidUID(t *testing.T) {
	for _, uid := range []string{"0", "1000", "65534", "4294967294"} {
		if !ValidUID(uid) {
			t.Errorf("ValidUID(%q) = false", uid)
		}
	}
	for _, uid := range []string{"", "-1", "+1", "01000", "00", "1000 ", " 1000", "1e3", "4294967295", "4294967296",
		"99999999999", "../0", "S-1-5-18", "１０００"} {
		if ValidUID(uid) {
			t.Errorf("ValidUID(%q) = true", uid)
		}
	}
}

func TestClaimNeedsThePlatformsLeave(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	notHere := errors.New("not at this machine")
	m.refused = map[string]error{bob: notHere}
	service, _, _ := start(t, root, m)
	if err := service.Claim(context.Background(), as(bob, 2)); !errors.Is(err, notHere) || m.restarts != 0 {
		t.Fatalf("a refused claim = %v after %d restarts", err, m.restarts)
	}
	if err := service.TakeOver(context.Background(), elevated(bob, 2), func() error { t.Fatal("stopped"); return nil }); !errors.Is(err, notHere) {
		t.Fatalf("a refused take-over = %v", err)
	}
	if _, ok, _ := LoadRecord(root); ok {
		t.Fatal("recorded a refused owner")
	}
	if err := service.Claim(context.Background(), as(alice, 1)); !errors.Is(err, control.ErrRestarting) {
		t.Fatalf("claim = %v", err)
	}

	service, _, _ = start(t, root, m)
	m.refused[alice] = notHere
	if err := service.Claim(context.Background(), as(alice, 3)); err != nil {
		t.Fatalf("the owner's claim = %v", err)
	}
}

func TestAClaimPastItsDeadlineMakesNoOwner(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	service, _, _ := start(t, root, m)
	ended, cancel := context.WithCancel(context.Background())
	cancel()
	if err := service.Claim(ended, as(alice, 1)); !errors.Is(err, context.Canceled) || m.restarts != 0 {
		t.Fatalf("a claim past its deadline = %v after %d restarts", err, m.restarts)
	}
	if err := service.TakeOver(ended, elevated(bob, 2), func() error { t.Fatal("stopped"); return nil }); !errors.Is(err, context.Canceled) {
		t.Fatalf("a take-over past its deadline = %v", err)
	}
	if _, ok, _ := LoadRecord(root); ok {
		t.Fatal("recorded an owner past the claim's deadline")
	}
}

func TestAClaimThatWaitedPastItsDeadlineMakesNoOwner(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	service, _, _ := start(t, root, m)
	ctx, cancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	m.asked = func() {
		service.mu.Lock()
		go func() {
			<-ctx.Done()
			service.mu.Unlock()
		}()
	}
	claimed := make(chan error, 1)
	go func() { claimed <- service.Claim(ctx, as(alice, 1)) }()
	if err := <-claimed; !errors.Is(err, context.DeadlineExceeded) || m.restarts != 0 {
		t.Fatalf("a claim that waited past its deadline = %v after %d restarts", err, m.restarts)
	}
	if _, ok, _ := LoadRecord(root); ok {
		t.Fatal("recorded an owner past the claim's deadline")
	}
}

func TestClaimRestartsForANewOwner(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	service, _, home := start(t, root, m)
	if home != "" || m.secured[root] != "" || m.secured[filepath.Join(root, usersDir)] != "" {
		t.Fatalf("home %q, secured %v", home, m.secured)
	}
	if users, err := os.ReadDir(filepath.Join(root, usersDir)); err != nil || len(users) != 0 {
		t.Fatalf("users = %v, %v", users, err)
	}
	if got := service.Ownership(as(alice, 1)); got != controlpb.Ownership_OWNERSHIP_AVAILABLE {
		t.Fatalf("ownership = %v", got)
	}
	if err := service.Admit(as(alice, 1)); !errors.Is(err, control.ErrNotClaimed) {
		t.Fatalf("admit before a claim: %v", err)
	}
	if err := service.Claim(context.Background(), as(alice, 1)); !errors.Is(err, control.ErrRestarting) || m.restarts != 1 {
		t.Fatalf("claim = %v after %d restarts", err, m.restarts)
	}
	if err := service.Admit(as(alice, 1)); !errors.Is(err, control.ErrRestarting) {
		t.Fatalf("admit while restarting: %v", err)
	}
	if err := service.Claim(context.Background(), as(alice, 1)); !errors.Is(err, control.ErrRestarting) || m.restarts != 1 {
		t.Fatalf("second claim = %v after %d restarts", err, m.restarts)
	}

	service, _, home = start(t, root, m)
	if home != Home(root, alice) || m.secured[home] != alice {
		t.Fatalf("home %q, secured %v", home, m.secured)
	}
	if _, err := os.Stat(filepath.Join(home, "GeoSite.dat")); !os.IsNotExist(err) {
		t.Fatalf("unexpected GEO data: %v", err)
	}
	if err := service.Admit(as(alice, 1)); err != nil {
		t.Fatal(err)
	}
	if got := service.Ownership(as(alice, 1)); got != controlpb.Ownership_OWNERSHIP_CALLER {
		t.Fatalf("owner's ownership = %v", got)
	}
	if got := service.Ownership(as(bob, 2)); got != controlpb.Ownership_OWNERSHIP_AVAILABLE {
		t.Fatalf("other user's ownership = %v", got)
	}
	if err := service.Admit(as(bob, 2)); !errors.Is(err, control.ErrNotClaimed) {
		t.Fatalf("admit another user: %v", err)
	}
	if err := service.Claim(context.Background(), as(alice, 3)); err != nil || m.restarts != 1 {
		t.Fatalf("owner's claim = %v after %d restarts", err, m.restarts)
	}
	if record, _, _ := LoadRecord(root); record != (Record{SID: alice, Session: 3}) {
		t.Fatalf("record = %+v", record)
	}
	if err := service.Claim(context.Background(), as("not a user", 2)); err == nil {
		t.Fatal("claimed without a user ID")
	}
}

func TestOtherUserWaitsForTheTunnel(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	service, core, _ := start(t, root, m)
	core.running = true
	if got := service.Ownership(as(bob, 2)); got != controlpb.Ownership_OWNERSHIP_OTHER {
		t.Fatalf("ownership = %v", got)
	}
	if err := service.Admit(as(bob, 2)); !errors.Is(err, control.ErrOwnedByOtherUser) {
		t.Fatalf("admit = %v", err)
	}
	if err := service.Claim(context.Background(), as(bob, 2)); !errors.Is(err, control.ErrOwnedByOtherUser) || m.restarts != 0 {
		t.Fatalf("claim = %v after %d restarts", err, m.restarts)
	}
	core.running = false
	if err := service.Claim(context.Background(), as(bob, 2)); !errors.Is(err, control.ErrRestarting) || m.restarts != 1 {
		t.Fatalf("claim of a stopped tunnel = %v after %d restarts", err, m.restarts)
	}
	if _, _, home := start(t, root, m); home != Home(root, bob) {
		t.Fatalf("home = %q", home)
	}
}

func TestTunnelRecoveryIsScopedToLogon(t *testing.T) {
	for _, tc := range []struct {
		name    string
		session uint32
		logon   int64
		recover bool
	}{
		{"service restart", 1, 1001, true},
		{"new session", 4, 1004, false},
		{"reused session after reboot", 1, 2001, false},
		{"cannot query logon", 1, 0, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			root, m := t.TempDir(), newMachine()
			m.sessions[1] = alice
			if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
				t.Fatal(err)
			}
			service, core, home := start(t, root, m)
			core.running = true
			if err := service.Applied(profile(false), current); err != nil {
				t.Fatal(err)
			}
			if !(kept{home}).wasRunning() {
				t.Fatal("connection intent was not kept")
			}
			m.sessions = map[uint32]string{tc.session: alice}
			m.logons = map[uint32]int64{tc.session: tc.logon}
			service, core, _ = start(t, root, m)
			if core.running != tc.recover || service.ResumeAllowed() != tc.recover {
				t.Fatalf("running=%v allowed=%v, want %v", core.running, service.ResumeAllowed(), tc.recover)
			}
			if tc.recover && (len(core.resumed) != 1 || !proto.Equal(core.resumed[0], profile(false))) {
				t.Fatalf("resumed %v", core.resumed)
			}
			if !tc.recover && (len(core.resumed) != 0 || (kept{home}).wasRunning()) {
				t.Fatal("previous logon's connection survived")
			}
		})
	}
}

func TestNewLoginWaitsForExplicitConnection(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	m.sessions[1] = alice
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	service, core, home := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(false), current); err != nil {
		t.Fatal(err)
	}
	m.sessions = map[uint32]string{}
	service, core, _ = start(t, root, m)
	m.sessions[2] = bob
	signIn(t, service, 2)
	if len(core.resumed) != 0 {
		t.Fatal("resumed for another user")
	}
	m.sessions[4] = alice
	if service.ResumeAllowed() {
		t.Fatal("recovery allowed before logon verification")
	}
	signIn(t, service, 4)
	if len(core.resumed) != 0 || (kept{home}).wasRunning() {
		t.Fatal("resumed at a new login")
	}
	core.running = true
	if err := service.Applied(profile(false), current); err != nil {
		t.Fatal(err)
	}
	service, core, _ = start(t, root, m)
	if !core.running {
		t.Fatal("explicit start did not allow same-logon recovery")
	}
	signOut(t, service, 2)
	if !core.running {
		t.Fatal("stopped for another user's logoff")
	}
	delete(m.sessions, 4)
	signOut(t, service, 4)
	if core.running || (kept{home}).wasRunning() {
		t.Fatal("owner logoff retained connection intent")
	}
	m.sessions[5] = alice
	signIn(t, service, 5)
	if core.running {
		t.Fatal("resumed after logoff")
	}
}

func TestLegacyOwnerDoesNotRecoverAcrossLogin(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	m.sessions[1] = alice
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	service, core, _ := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(false), current); err != nil {
		t.Fatal(err)
	}
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	service, core, _ = start(t, root, m)
	if core.running || service.ResumeAllowed() {
		t.Fatal("legacy state silently resumed")
	}
}

func TestStopIntentIsKeptBeforeTheCoreCanStop(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	m.sessions[1], m.sessions[2] = alice, bob
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	service, core, home := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(false), current); err != nil {
		t.Fatal(err)
	}
	if err := service.StopRequested(as(bob, 2), supersede); !errors.Is(err, control.ErrOwnedByOtherUser) {
		t.Fatalf("other user stopped the owner: %v", err)
	}
	if !service.ResumeAllowed() {
		t.Fatal("the other user's refusal changed the owner's intent")
	}
	if err := service.StopRequested(as(alice, 1), supersede); err != nil {
		t.Fatal(err)
	}
	if !core.running || (kept{home}).wasRunning() || service.ResumeAllowed() {
		t.Fatal("stop intent was not kept independently of core cleanup")
	}
	_, restarted, _ := start(t, root, m)
	if restarted.running || len(restarted.resumed) != 0 {
		t.Fatal("service recovery undid the user's disconnect")
	}
}

func TestSystemProxyIsTheOwners(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	theirs := sysproxy.Settings{Flags: sysproxy.Direct | sysproxy.AutoDetect, AutoConfigURL: "http://wpad/wpad.dat"}
	m.sessions[1], m.proxies[alice] = alice, theirs
	m.sessions[2], m.proxies[bob] = bob, sysproxy.Settings{Flags: sysproxy.Direct}
	service, core, home := start(t, root, m)

	if err := service.SetSystemProxy(true); !errors.Is(err, engine.ErrNotRunning) {
		t.Fatalf("set while stopped: %v", err)
	}
	core.running = true
	if err := service.Applied(profile(true), current); err != nil {
		t.Fatal(err)
	}
	if m.proxies[alice] != sysproxy.Core(7735) || !service.SystemProxyEnabled() {
		t.Fatalf("alice's proxy = %+v", m.proxies[alice])
	}
	if m.proxies[bob] != (sysproxy.Settings{Flags: sysproxy.Direct}) {
		t.Fatalf("bob's proxy = %+v", m.proxies[bob])
	}
	if err := service.SetSystemProxy(false); err != nil {
		t.Fatal(err)
	}
	if m.proxies[alice] != theirs || service.SystemProxyEnabled() {
		t.Fatalf("alice's proxy = %+v after turning it off", m.proxies[alice])
	}
	if saved, _ := (kept{home}).profile(); saved.GetOptions().GetSystemProxyEnabled() || !(kept{home}).wasRunning() {
		t.Fatalf("kept %v", saved)
	}
	if err := service.SetSystemProxy(true); err != nil {
		t.Fatal(err)
	}

	delete(m.sessions, 1)
	signOut(t, service, 1)
	if _, saved, _ := (kept{home}).previousProxy(); !saved || service.SystemProxyEnabled() {
		t.Fatalf("saved %v, enabled %v after sign-out", saved, service.SystemProxyEnabled())
	}
	m.sessions[3] = alice
	signIn(t, service, 3)
	if core.running || m.proxies[alice] != theirs {
		t.Fatalf("running %v, proxy %+v before explicit connection", core.running, m.proxies[alice])
	}
	core.running = true
	if err := service.Applied(profile(true), current); err != nil {
		t.Fatal(err)
	}
	if !core.running || m.proxies[alice] != sysproxy.Core(7735) {
		t.Fatalf("running %v, proxy %+v after sign-in", core.running, m.proxies[alice])
	}
	service.Close()
	if m.proxies[alice] != theirs || !(kept{home}).wasRunning() {
		t.Fatalf("proxy %+v after the service stopped", m.proxies[alice])
	}
	service, core, _ = start(t, root, m)
	if !core.running || m.proxies[alice] != sysproxy.Core(7735) {
		t.Fatalf("running %v, proxy %+v after the service started", core.running, m.proxies[alice])
	}
	core.running = false
	if err := service.Stopped(); err != nil {
		t.Fatal(err)
	}
	if _, saved, _ := (kept{home}).previousProxy(); saved || m.proxies[alice] != theirs {
		t.Fatalf("saved %v, proxy %+v after Stop", saved, m.proxies[alice])
	}
}

func TestAStaleSystemProxyOfOursIsReplaced(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	m.sessions[1], m.proxies[alice] = alice, sysproxy.Core(7890)
	service, core, home := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(true), current); err != nil {
		t.Fatal(err)
	}
	if m.proxies[alice] != sysproxy.Core(7735) {
		t.Fatalf("alice's proxy = %+v after connecting", m.proxies[alice])
	}
	unset := sysproxy.Settings{Flags: sysproxy.Direct}
	if previous, saved, _ := (kept{home}).previousProxy(); !saved || previous != unset {
		t.Fatalf("kept %+v (%v) as alice's own", previous, saved)
	}
	if err := service.SetSystemProxy(false); err != nil {
		t.Fatal(err)
	}
	if m.proxies[alice] != unset {
		t.Fatalf("alice's proxy = %+v after turning it off", m.proxies[alice])
	}

	if err := (kept{home}).savePreviousProxy(sysproxy.Core(7890)); err != nil {
		t.Fatal(err)
	}
	if err := service.SetSystemProxy(true); err != nil {
		t.Fatal(err)
	}
	if err := service.SetSystemProxy(false); err != nil {
		t.Fatal(err)
	}
	if m.proxies[alice] != unset {
		t.Fatalf("alice's proxy = %+v restored from what an earlier version kept", m.proxies[alice])
	}
	for _, settings := range []sysproxy.Settings{
		{Flags: sysproxy.Direct | sysproxy.Proxy, Server: "127.0.0.1:7890"},
		{Flags: sysproxy.Direct | sysproxy.Proxy, Server: "proxy.example:7890", Bypass: sysproxy.Bypass},
	} {
		if sysproxy.Ours(settings) {
			t.Errorf("%+v taken for the service's own", settings)
		}
	}
}

func TestFormerOwnerGetsTheirProxyBack(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	theirs := sysproxy.Settings{Flags: sysproxy.Direct}
	m.sessions[1], m.proxies[alice] = alice, theirs
	service, core, _ := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(true), current); err != nil {
		t.Fatal(err)
	}
	delete(m.sessions, 1)
	signOut(t, service, 1)
	m.sessions[2] = bob
	if err := service.Claim(context.Background(), as(bob, 2)); !errors.Is(err, control.ErrRestarting) {
		t.Fatal(err)
	}
	service, _, _ = start(t, root, m)
	m.sessions[3] = alice
	signIn(t, service, 3)
	if m.proxies[alice] != theirs {
		t.Fatalf("alice's proxy = %+v", m.proxies[alice])
	}
	if _, saved, _ := (kept{Home(root, alice)}).previousProxy(); saved {
		t.Fatal("alice's settings are still kept")
	}
}

func TestFailedResumeGivesTheProxyBack(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	theirs := sysproxy.Settings{Flags: sysproxy.Direct}
	m.sessions[1], m.proxies[alice] = alice, theirs
	service, core, home := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(true), current); err != nil {
		t.Fatal(err)
	}
	service, _, err := Open(context.Background(), root, m, slog.New(slog.NewTextHandler(io.Discard, nil)))
	if err != nil {
		t.Fatal(err)
	}
	core = &fakeCore{host: service, resumeErr: errors.New("apply_failed: listen tcp 127.0.0.1:7890: address already in use")}
	service.Attach(core)
	settle(t, service)
	if core.failedResumes != 1 || core.running {
		t.Fatalf("%d failed resumes, running %v", core.failedResumes, core.running)
	}
	if m.proxies[alice] != theirs || service.SystemProxyEnabled() {
		t.Fatalf("alice's proxy = %+v", m.proxies[alice])
	}
	if _, saved, _ := (kept{home}).previousProxy(); saved {
		t.Fatal("alice's settings are still kept")
	}
}

func TestClaimRestartGivesTheProxyToTheFormerOwner(t *testing.T) {
	for _, signedIn := range []bool{false, true} {
		t.Run(fmt.Sprintf("signed in %v", signedIn), func(t *testing.T) {
			root, m := t.TempDir(), newMachine()
			if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
				t.Fatal(err)
			}
			theirs := sysproxy.Settings{Flags: sysproxy.Direct | sysproxy.AutoProxyURL, AutoConfigURL: "http://corp/pac"}
			bobs := sysproxy.Settings{Flags: sysproxy.Direct}
			m.sessions[1], m.proxies[alice] = alice, theirs
			service, core, home := start(t, root, m)
			core.running = true
			if err := service.Applied(profile(true), current); err != nil {
				t.Fatal(err)
			}
			delete(m.sessions, 1)
			signOut(t, service, 1)
			m.sessions[2], m.proxies[bob] = bob, bobs
			if err := service.Claim(context.Background(), as(bob, 2)); !errors.Is(err, control.ErrRestarting) {
				t.Fatalf("claim = %v", err)
			}
			if signedIn {
				m.sessions[3] = alice
			}
			service.Close()
			if m.proxies[bob] != bobs {
				t.Fatalf("bob's proxy = %+v", m.proxies[bob])
			}
			if _, saved, _ := (kept{Home(root, bob)}).previousProxy(); saved {
				t.Fatal("alice's settings were kept as bob's")
			}
			_, saved, _ := (kept{home}).previousProxy()
			if signedIn && (saved || m.proxies[alice] != theirs) {
				t.Fatalf("saved %v, alice's proxy %+v as the service stopped", saved, m.proxies[alice])
			}
			if !signedIn && (!saved || m.proxies[alice] != sysproxy.Core(7735)) {
				t.Fatalf("saved %v, alice's proxy %+v while she is away", saved, m.proxies[alice])
			}
			if record, _, _ := LoadRecord(root); record != (Record{SID: bob, Session: 2}) {
				t.Fatalf("record = %+v", record)
			}

			service, _, _ = start(t, root, m)
			m.sessions[4] = alice
			signIn(t, service, 4)
			if m.proxies[alice] != theirs || m.proxies[bob] != bobs {
				t.Fatalf("alice's proxy %+v, bob's %+v", m.proxies[alice], m.proxies[bob])
			}
			if _, saved, _ := (kept{home}).previousProxy(); saved {
				t.Fatal("alice's settings are still kept")
			}
		})
	}
}

func TestAdministratorTakesOver(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	theirs := sysproxy.Settings{Flags: sysproxy.Direct}
	m.sessions[1], m.proxies[alice] = alice, theirs
	m.sessions[2] = bob
	service, core, home := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(true), current); err != nil {
		t.Fatal(err)
	}

	if err := service.TakeOver(context.Background(), as(bob, 2), core.stop); !errors.Is(err, control.ErrOwnedByOtherUser) {
		t.Fatalf("a take-over without an administrator's rights: %v", err)
	}
	if core.stops != 0 || !core.running || m.restarts != 0 || m.proxies[alice] != sysproxy.Core(7735) {
		t.Fatalf("%d stops, running %v, %d restarts", core.stops, core.running, m.restarts)
	}
	core.stopErr = errors.New("stuck")
	if err := service.TakeOver(context.Background(), elevated(bob, 2), core.stop); err == nil || errors.Is(err, control.ErrRestarting) {
		t.Fatalf("a take-over that could not stop the tunnel: %v", err)
	}
	if record, _, _ := LoadRecord(root); record.SID != alice || m.restarts != 0 {
		t.Fatalf("record %+v after %d restarts", record, m.restarts)
	}
	core.stopErr = nil
	if err := service.TakeOver(context.Background(), elevated(bob, 2), core.stop); !errors.Is(err, control.ErrRestarting) {
		t.Fatalf("take-over = %v", err)
	}
	if core.stops != 2 || core.running || m.restarts != 1 {
		t.Fatalf("%d stops, running %v, %d restarts", core.stops, core.running, m.restarts)
	}
	if m.proxies[alice] != theirs || (kept{home}).wasRunning() {
		t.Fatalf("alice's proxy %+v, was_running %v", m.proxies[alice], (kept{home}).wasRunning())
	}
	if _, saved, _ := (kept{home}).previousProxy(); saved {
		t.Fatal("alice's settings are still kept")
	}
	if record, _, _ := LoadRecord(root); record != (Record{SID: bob, Session: 2}) {
		t.Fatalf("record = %+v", record)
	}
	if err := service.Admit(as(alice, 1)); !errors.Is(err, control.ErrRestarting) {
		t.Fatalf("admit the former owner while restarting: %v", err)
	}

	service, core, home = start(t, root, m)
	if home != Home(root, bob) {
		t.Fatalf("home = %q", home)
	}
	if err := service.Admit(as(bob, 2)); err != nil {
		t.Fatal(err)
	}
	core.running = true
	if err := service.Admit(as(alice, 1)); !errors.Is(err, control.ErrOwnedByOtherUser) {
		t.Fatalf("admit the former owner: %v", err)
	}
	m.sessions[3] = alice
	signIn(t, service, 3)
	if len(core.resumed) != 0 {
		t.Fatalf("resumed %v", core.resumed)
	}
	if err := service.TakeOver(context.Background(), elevated(bob, 4), core.stop); err != nil || core.stops != 0 {
		t.Fatalf("the owner's take-over = %v after %d stops", err, core.stops)
	}
	core.running = false
	if err := service.TakeOver(context.Background(), elevated(alice, 3), core.stop); !errors.Is(err, control.ErrRestarting) || core.stops != 0 {
		t.Fatalf("a take-over of a stopped tunnel = %v after %d stops", err, core.stops)
	}
}

func TestTakeOverKeepsTheProxyForTheNextSignIn(t *testing.T) {
	root, m := t.TempDir(), newMachine()
	if err := SaveRecord(root, Record{SID: alice, Session: 1}); err != nil {
		t.Fatal(err)
	}
	theirs := sysproxy.Settings{Flags: sysproxy.Direct | sysproxy.AutoDetect}
	m.sessions[1], m.proxies[alice] = alice, theirs
	service, core, home := start(t, root, m)
	core.running = true
	if err := service.Applied(profile(true), current); err != nil {
		t.Fatal(err)
	}
	delete(m.sessions, 1)
	m.sessions[2] = bob
	if err := service.TakeOver(context.Background(), elevated(bob, 2), core.stop); !errors.Is(err, control.ErrRestarting) {
		t.Fatalf("take-over = %v", err)
	}
	if _, saved, _ := (kept{home}).previousProxy(); !saved || m.proxies[alice] != sysproxy.Core(7735) {
		t.Fatalf("saved %v, alice's proxy %+v", saved, m.proxies[alice])
	}
	service, _, _ = start(t, root, m)
	m.sessions[3] = alice
	signIn(t, service, 3)
	if m.proxies[alice] != theirs {
		t.Fatalf("alice's proxy = %+v", m.proxies[alice])
	}
	if _, saved, _ := (kept{home}).previousProxy(); saved {
		t.Fatal("alice's settings are still kept")
	}
}
