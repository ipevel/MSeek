//go:build windows

package peer

import (
	"context"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"syscall"
	"testing"
	"time"
	"unsafe"

	"github.com/Microsoft/go-winio"
	"golang.org/x/sys/windows"
)

func verifySelf(t *testing.T, verify Verifier) (Identity, error) {
	t.Helper()
	name := fmt.Sprintf(`\\.\pipe\mseek-peer-test-%d-%d`, os.Getpid(), time.Now().UnixNano())
	listener, err := winio.ListenPipe(name, nil)
	if err != nil {
		t.Fatal(err)
	}
	defer listener.Close()
	type result struct {
		identity Identity
		err      error
	}
	results := make(chan result, 1)
	go func() {
		accepted, err := listener.Accept()
		if err != nil {
			results <- result{err: err}
			return
		}
		conn, identity, err := verify(accepted)
		if err != nil {
			accepted.Close()
		} else {
			conn.Close()
		}
		results <- result{identity, err}
	}()
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	client, err := winio.DialPipeContext(ctx, name)
	if err != nil {
		t.Fatal(err)
	}
	defer client.Close()
	got := <-results
	return got.identity, got.err
}

func TestPipeClientVerifier(t *testing.T) {
	executable, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	var session uint32
	if err := windows.ProcessIdToSessionId(uint32(os.Getpid()), &session); err != nil {
		t.Fatal(err)
	}
	t.Logf("the test runs in session %d", session)
	identity, err := verifySelf(t, PipeClientVerifier(executable, "", Signer{}))
	switch {
	case session == 0 && (err == nil || !strings.Contains(err.Error(), "session")):
		t.Fatalf("a client in session 0: %+v, %v", identity, err)
	case session != 0 && err != nil:
		t.Fatal(err)
	case session != 0:
		user, err := windows.GetCurrentProcessToken().GetTokenUser()
		if err != nil {
			t.Fatal(err)
		}
		if identity.UserID != user.User.Sid.String() || identity.SessionID != session ||
			identity.Administrator != elevated(t) {
			t.Fatalf("identity = %+v", identity)
		}
	}

	copied := filepath.Join(t.TempDir(), "MSeek.exe")
	raw, err := os.ReadFile(executable)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(copied, raw, 0o700); err != nil {
		t.Fatal(err)
	}
	if _, err := verifySelf(t, PipeClientVerifier(copied, "", Signer{})); err == nil || !strings.Contains(err.Error(), "installed UI") {
		t.Fatalf("a client that is not the installed UI: %v", err)
	}
	if _, err := verifySelf(t, PipeClientVerifier(filepath.Join(t.TempDir(), "missing.exe"), "", Signer{})); err == nil {
		t.Fatal("accepted a client while the UI is not installed")
	}
	if session != 0 {
		release := Signer{Name: testSigner, EKU: testSignerEKU}
		if _, err := verifySelf(t, PipeClientVerifier(executable, "", release)); err == nil || !strings.Contains(err.Error(), "signature") {
			t.Fatalf("an unsigned client: %v", err)
		}
	}
}

func TestVerifiedConnLocksTheExecutable(t *testing.T) {
	executable := filepath.Join(t.TempDir(), "MSeek.exe")
	if err := os.WriteFile(executable, []byte("MZ"), 0o700); err != nil {
		t.Fatal(err)
	}
	image, err := openLocked(executable)
	if err != nil {
		t.Fatal(err)
	}
	held := &heldHandles{}
	held.add(image)
	conn := &verifiedConn{Conn: nopConn{}, held: held}
	if file, err := os.OpenFile(executable, os.O_WRONLY, 0); err == nil {
		file.Close()
		t.Fatal("opened a held executable for writing")
	}
	if err := os.Rename(executable, executable+".old"); err == nil {
		t.Fatal("renamed a held executable")
	}
	if err := conn.Close(); err != nil {
		t.Fatal(err)
	}
	if err := os.Rename(executable, executable+".old"); err != nil {
		t.Fatalf("the executable is still held after Close: %v", err)
	}
}

func TestTrustedSigner(t *testing.T) {
	executable, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	image, err := openLocked(executable)
	if err != nil {
		t.Fatal(err)
	}
	defer windows.CloseHandle(image)
	if name, _, err := TrustedSigner(executable, image); err == nil {
		t.Fatalf("an unsigned test binary is signed by %q", name)
	}
	edge := filepath.Join(os.Getenv("ProgramFiles(x86)"), `Microsoft\Edge\Application\msedge.exe`)
	signed, err := openLocked(edge)
	if err != nil {
		t.Skipf("no signed program to read: %v", err)
	}
	defer windows.CloseHandle(signed)
	name, certificate, err := TrustedSigner(edge, signed)
	if err != nil || name != "Microsoft Corporation" {
		t.Fatalf("Edge is signed by %q: %v", name, err)
	}
	if err := (Signer{Name: name, EKU: "1.3.6.1.5.5.7.3.3"}).check(name, certificate); err != nil {
		t.Fatalf("Edge's certificate is not for code signing: %v", err)
	}
	if err := (Signer{Name: name, EKU: testSignerEKU}).check(name, certificate); err == nil {
		t.Fatal("Edge's certificate has MSeek's extended key usage")
	}
}

func elevated(t *testing.T) bool {
	t.Helper()
	admins, err := windows.CreateWellKnownSid(windows.WinBuiltinAdministratorsSid)
	if err != nil {
		t.Fatal(err)
	}
	member, err := windows.Token(0).IsMember(admins)
	if err != nil {
		t.Fatal(err)
	}
	return member
}

var createRestrictedToken = windows.NewLazySystemDLL("advapi32.dll").NewProc("CreateRestrictedToken")

func filtered(t *testing.T) windows.Token {
	t.Helper()
	var own windows.Token
	if err := windows.OpenProcessToken(windows.CurrentProcess(), windows.TOKEN_ALL_ACCESS, &own); err != nil {
		t.Fatal(err)
	}
	defer own.Close()
	admins, err := windows.CreateWellKnownSid(windows.WinBuiltinAdministratorsSid)
	if err != nil {
		t.Fatal(err)
	}
	disable := windows.SIDAndAttributes{Sid: admins}
	var token windows.Token
	if ok, _, err := createRestrictedToken.Call(uintptr(own), 0, 1, uintptr(unsafe.Pointer(&disable)),
		0, 0, 0, 0, uintptr(unsafe.Pointer(&token))); ok == 0 {
		t.Fatalf("restrict the token: %v", err)
	}
	t.Cleanup(func() { token.Close() })
	return token
}

func TestAdministrator(t *testing.T) {
	own, err := windows.OpenCurrentProcessToken()
	if err != nil {
		t.Fatal(err)
	}
	defer own.Close()
	admin, err := administrator(own)
	if err != nil {
		t.Fatal(err)
	}
	t.Logf("the test runs as an administrator: %v", admin)
	if admin != elevated(t) {
		t.Fatalf("administrator = %v, Windows says %v", admin, !admin)
	}
	if admin, err := administrator(filtered(t)); err != nil || admin {
		t.Fatalf("a filtered token: %v, %v", admin, err)
	}
}

func TestPipeClientVerifierHelper(t *testing.T) {
	executable, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	ui := filepath.Join(t.TempDir(), "MSeek.exe")
	if err := os.WriteFile(ui, []byte("MZ"), 0o700); err != nil {
		t.Fatal(err)
	}
	verify := PipeClientVerifier(ui, executable, Signer{})
	var session uint32
	if err := windows.ProcessIdToSessionId(uint32(os.Getpid()), &session); err != nil {
		t.Fatal(err)
	}
	identity, err := verifySelf(t, verify)
	switch {
	case session == 0:
		if err == nil || !strings.Contains(err.Error(), "session") {
			t.Fatalf("a helper in session 0: %+v, %v", identity, err)
		}
	case elevated(t):
		if err != nil || !identity.Administrator {
			t.Fatalf("an elevated helper: %+v, %v", identity, err)
		}
	default:
		if err == nil || !strings.Contains(err.Error(), "administrator") {
			t.Fatalf("a helper without an administrator's rights: %+v, %v", identity, err)
		}
	}
	if session == 0 || !elevated(t) {
		return
	}
	if _, err := verifyChild(t, verify, filtered(t)); err == nil || !strings.Contains(err.Error(), "administrator") {
		t.Fatalf("a helper with a filtered token: %v", err)
	}
}

const childPipeEnv = "MSEEK_PEER_TEST_PIPE"

func TestChildDialsThePipe(t *testing.T) {
	name := os.Getenv(childPipeEnv)
	if name == "" {
		t.Skip("only runs as verifyChild's client")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	conn, err := winio.DialPipeContext(ctx, name)
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	conn.SetReadDeadline(time.Now().Add(30 * time.Second))
	io.Copy(io.Discard, conn)
}

func verifyChild(t *testing.T, verify Verifier, token windows.Token) (Identity, error) {
	t.Helper()
	executable, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	return verifyChildAt(t, verify, token, executable)
}

func verifyChildAt(t *testing.T, verify Verifier, token windows.Token, executable string) (Identity, error) {
	t.Helper()
	name := fmt.Sprintf(`\\.\pipe\mseek-peer-test-%d-%d`, os.Getpid(), time.Now().UnixNano())
	listener, err := winio.ListenPipe(name, &winio.PipeConfig{SecurityDescriptor: "D:P(A;;GA;;;WD)"})
	if err != nil {
		t.Fatal(err)
	}
	defer listener.Close()
	child := exec.Command(executable, "-test.run=^TestChildDialsThePipe$")
	child.Env = append(os.Environ(), childPipeEnv+"="+name)
	child.SysProcAttr = &syscall.SysProcAttr{Token: syscall.Token(token)}
	if err := child.Start(); err != nil {
		t.Fatal(err)
	}
	defer func() {
		child.Process.Kill()
		child.Wait()
	}()
	type result struct {
		identity Identity
		err      error
	}
	results := make(chan result, 1)
	go func() {
		accepted, err := listener.Accept()
		if err != nil {
			results <- result{err: err}
			return
		}
		conn, identity, err := verify(accepted)
		if err != nil {
			accepted.Close()
		} else {
			conn.Close()
		}
		results <- result{identity, err}
	}()
	select {
	case got := <-results:
		return got.identity, got.err
	case <-time.After(30 * time.Second):
		t.Fatal("the child never connected")
	}
	return Identity{}, nil
}

type nopConn struct{ net.Conn }

func (nopConn) Close() error { return nil }

var _ io.Closer = (*verifiedConn)(nil)

func TestOpenLockedOpensNothingOnAShare(t *testing.T) {
	for _, path := range []string{`\\server\share\MSeek.exe`, `\\?\UNC\server\share\MSeek.exe`, `\\.\pipe\mseek`} {
		if _, err := openLocked(path); err == nil || !strings.Contains(err.Error(), "not on a drive of this computer") {
			t.Errorf("%s: %v", path, err)
		}
	}
	executable, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	image, err := openLocked(executable)
	if err != nil {
		t.Fatal(err)
	}
	windows.CloseHandle(image)
}

func linked(t *testing.T) (real, link string) {
	t.Helper()
	dir := t.TempDir()
	real, link = filepath.Join(dir, "real"), filepath.Join(dir, "link")
	if err := os.Mkdir(real, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(real, link); err != nil {
		t.Skipf("cannot make a link: %v", err)
	}
	return real, link
}

func TestOpenUnredirectedFollowsNoLink(t *testing.T) {
	real, link := linked(t)
	if err := os.WriteFile(filepath.Join(real, "MSeek.exe"), []byte("MZ"), 0o700); err != nil {
		t.Fatal(err)
	}
	image, err := openUnredirected(filepath.Join(real, "MSeek.exe"))
	if err != nil {
		t.Fatal(err)
	}
	windows.CloseHandle(image)
	if _, err := openUnredirected(filepath.Join(link, "MSeek.exe")); !errors.Is(err, windows.STATUS_REPARSE_POINT_ENCOUNTERED) {
		t.Fatalf("followed a link: %v", err)
	}
	installed, err := openLocked(filepath.Join(link, "MSeek.exe"))
	if err != nil {
		t.Fatal(err)
	}
	windows.CloseHandle(installed)
}

func TestAClientStartedThroughALinkIsVerified(t *testing.T) {
	real, link := linked(t)
	executable, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	raw, err := os.ReadFile(executable)
	if err != nil {
		t.Fatal(err)
	}
	name := filepath.Base(executable)
	if err := os.WriteFile(filepath.Join(real, name), raw, 0o700); err != nil {
		t.Fatal(err)
	}
	verify := PipeClientVerifier(filepath.Join(real, name), "", Signer{})
	_, err = verifyChildAt(t, verify, 0, filepath.Join(link, name))
	if err != nil && !strings.Contains(err.Error(), "session") {
		t.Fatal(err)
	}
}
