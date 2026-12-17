package owner

import (
	"encoding/binary"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"
	"os"

	"golang.org/x/sys/unix"
)

const (
	passMode = 0o711
	homeMode = 0o700
)

type dirs struct {
	owner       uint32
	setxattr    func(fd int, name string, data []byte) error
	removexattr func(fd int, name string) error
}

var rootDirs = dirs{
	owner:       0,
	setxattr:    func(fd int, name string, data []byte) error { return unix.Fsetxattr(fd, name, data, 0) },
	removexattr: unix.Fremovexattr,
}

const (
	accessACL  = "system.posix_acl_access"
	defaultACL = "system.posix_acl_default"
)

func (d dirs) secure(dir, reader string) error {
	var uid uint32
	if reader != "" {
		var ok bool
		if uid, ok = parseUID(reader); !ok {
			return fmt.Errorf("%q is not a uid", reader)
		}
	}
	if err := os.Mkdir(dir, homeMode); err != nil && !errors.Is(err, fs.ErrExist) {
		return err
	}
	fd, err := unix.Open(dir, unix.O_RDONLY|unix.O_DIRECTORY|unix.O_NOFOLLOW|unix.O_CLOEXEC, 0)
	if errors.Is(err, unix.ELOOP) || errors.Is(err, unix.ENOTDIR) {
		return fmt.Errorf("%s is not a plain directory", dir)
	} else if err != nil {
		return fmt.Errorf("open %s: %w", dir, err)
	}
	defer unix.Close(fd)
	var stat unix.Stat_t
	if err := unix.Fstat(fd, &stat); err != nil {
		return fmt.Errorf("inspect %s: %w", dir, err)
	}
	if stat.Uid != d.owner {
		return fmt.Errorf("%s belongs to uid %d, not to root", dir, stat.Uid)
	}
	if reader == "" {
		for _, name := range []string{accessACL, defaultACL} {
			if err := d.removexattr(fd, name); err != nil && !errors.Is(err, unix.ENODATA) && !unsupported(err) {
				return fmt.Errorf("clear the ACL of %s: %w", dir, err)
			}
		}
		if err := unix.Fchmod(fd, passMode); err != nil {
			return fmt.Errorf("secure %s: %w", dir, err)
		}
		return nil
	}
	if err := unix.Fchmod(fd, homeMode); err != nil {
		return fmt.Errorf("secure %s: %w", dir, err)
	}
	acl := readerACL(uid)
	for _, name := range []string{accessACL, defaultACL} {
		err := d.setxattr(fd, name, acl)
		if unsupported(err) {
			slog.Warn("the file system has no ACLs; the owner cannot read their home", "dir", dir, "error", err)
			return nil
		} else if err != nil {
			return fmt.Errorf("let user %d read %s: %w", uid, dir, err)
		}
	}
	return nil
}

func unsupported(err error) bool {
	return errors.Is(err, unix.EOPNOTSUPP) || errors.Is(err, unix.ENOTSUP)
}

const (
	aclVersion   = 2
	aclUserObj   = 0x01
	aclUser      = 0x02
	aclGroupObj  = 0x04
	aclMask      = 0x10
	aclOther     = 0x20
	aclUndefined = 0xffffffff

	aclRead    = 4
	aclWrite   = 2
	aclExecute = 1
)

func readerACL(uid uint32) []byte {
	entries := []struct {
		tag, permissions uint16
		id               uint32
	}{
		{aclUserObj, aclRead | aclWrite | aclExecute, aclUndefined},
		{aclUser, aclRead | aclExecute, uid},
		{aclGroupObj, 0, aclUndefined},
		{aclMask, aclRead | aclExecute, aclUndefined},
		{aclOther, 0, aclUndefined},
	}
	acl := binary.LittleEndian.AppendUint32(nil, aclVersion)
	for _, entry := range entries {
		acl = binary.LittleEndian.AppendUint16(acl, entry.tag)
		acl = binary.LittleEndian.AppendUint16(acl, entry.permissions)
		acl = binary.LittleEndian.AppendUint32(acl, entry.id)
	}
	return acl
}
