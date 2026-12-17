//go:build windows

package owner

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"unsafe"

	"golang.org/x/sys/windows"

	"github.com/ipevel/MSeek/core/internal/peer"
	"github.com/ipevel/MSeek/core/internal/power"
	"github.com/ipevel/MSeek/core/internal/sysproxy"
)

const (
	rootSDDL = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"
	homeSDDL = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FR;;;%s)"
)

func Windows(restart func()) Platform { return windowsPlatform{restart: restart} }

type windowsPlatform struct{ restart func() }

func (p windowsPlatform) Restart() { p.restart() }

func (windowsPlatform) NetworkReady() bool { return power.NetworkAvailable() }

func (windowsPlatform) MayClaim(context.Context, peer.Identity) error { return nil }

func (windowsPlatform) ReadProxy(session uint32) (sysproxy.Settings, error) {
	return sysproxy.Read(session)
}

func (windowsPlatform) WriteProxy(session uint32, settings sysproxy.Settings) error {
	return sysproxy.Write(session, settings)
}

func (windowsPlatform) SecureDir(dir, reader string) error { return secureDir(dir, reader) }

func secureDir(dir, reader string) error {
	sddl := rootSDDL
	if reader != "" {
		if !ValidSID(reader) {
			return fmt.Errorf("%q is not a SID", reader)
		}
		sddl = fmt.Sprintf(homeSDDL, reader)
	}
	created := true
	if err := os.Mkdir(dir, 0o700); errors.Is(err, fs.ErrExist) {
		created = false
	} else if err != nil {
		return err
	}
	if err := checkDir(dir, created); err != nil {
		return err
	}
	descriptor, err := windows.SecurityDescriptorFromString(sddl)
	if err != nil {
		return err
	}
	owner, _, err := descriptor.Owner()
	if err != nil {
		return err
	}
	dacl, _, err := descriptor.DACL()
	if err != nil {
		return err
	}
	information := windows.SECURITY_INFORMATION(windows.OWNER_SECURITY_INFORMATION |
		windows.DACL_SECURITY_INFORMATION | windows.PROTECTED_DACL_SECURITY_INFORMATION)
	if err := windows.SetNamedSecurityInfo(dir, windows.SE_FILE_OBJECT, information, owner, nil, dacl, nil); err != nil {
		return fmt.Errorf("secure %s: %w", dir, err)
	}
	return nil
}

func checkDir(dir string, created bool) error {
	path, err := windows.UTF16PtrFromString(dir)
	if err != nil {
		return err
	}
	attributes, err := windows.GetFileAttributes(path)
	if err != nil {
		return fmt.Errorf("inspect %s: %w", dir, err)
	}
	if attributes&windows.FILE_ATTRIBUTE_REPARSE_POINT != 0 || attributes&windows.FILE_ATTRIBUTE_DIRECTORY == 0 {
		return fmt.Errorf("%s is not a plain directory", dir)
	}
	if created {
		return nil
	}
	descriptor, err := windows.GetNamedSecurityInfo(dir, windows.SE_FILE_OBJECT, windows.OWNER_SECURITY_INFORMATION)
	if err != nil {
		return fmt.Errorf("read the owner of %s: %w", dir, err)
	}
	owner, _, err := descriptor.Owner()
	if err != nil {
		return err
	}
	if !owner.IsWellKnown(windows.WinLocalSystemSid) && !owner.IsWellKnown(windows.WinBuiltinAdministratorsSid) {
		return fmt.Errorf("%s belongs to %s, not to SYSTEM or Administrators", dir, owner)
	}
	return nil
}

func (windowsPlatform) SessionUser(session uint32) (string, error) {
	var token windows.Token
	if err := windows.WTSQueryUserToken(session, &token); err != nil {
		return "", err
	}
	defer token.Close()
	user, err := token.GetTokenUser()
	if err != nil {
		return "", err
	}
	return user.User.Sid.String(), nil
}

func (p windowsPlatform) SignedIn(sid string) []uint32 {
	var sessions *windows.WTS_SESSION_INFO
	var count uint32
	if err := windows.WTSEnumerateSessions(0, 0, 1, &sessions, &count); err != nil {
		return nil
	}
	defer windows.WTSFreeMemory(uintptr(unsafe.Pointer(sessions)))
	var found []uint32
	for _, session := range unsafe.Slice(sessions, count) {
		if session.State != windows.WTSActive && session.State != windows.WTSDisconnected {
			continue
		}
		if user, err := p.SessionUser(session.SessionID); err == nil && user == sid {
			found = append(found, session.SessionID)
		}
	}
	return found
}

type wtsInfo struct {
	State, SessionID                                                   uint32
	IncomingBytes, OutgoingBytes                                       uint32
	IncomingFrames, OutgoingFrames                                     uint32
	IncomingCompressedBytes, OutgoingCompressedBytes                   uint32
	WinStationName                                                     [32]uint16
	Domain                                                             [17]uint16
	UserName                                                           [21]uint16
	ConnectTime, DisconnectTime, LastInputTime, LogonTime, CurrentTime int64
}

var querySessionInformation = windows.NewLazySystemDLL("wtsapi32.dll").NewProc("WTSQuerySessionInformationW")

func (windowsPlatform) SessionLogonTime(session uint32) (int64, error) {
	var info *wtsInfo
	var size uint32
	ok, _, err := querySessionInformation.Call(0, uintptr(session), 24,
		uintptr(unsafe.Pointer(&info)), uintptr(unsafe.Pointer(&size)))
	if ok == 0 {
		return 0, fmt.Errorf("query session logon time: %w", err)
	}
	defer windows.WTSFreeMemory(uintptr(unsafe.Pointer(info)))
	if info == nil || uintptr(size) < unsafe.Sizeof(wtsInfo{}) || info.SessionID != session || info.LogonTime <= 0 {
		return 0, errors.New("session has no valid logon time")
	}
	return info.LogonTime, nil
}
