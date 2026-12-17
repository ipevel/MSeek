package owner

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"math"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

const (
	recordFile = "owner.json"
	usersDir   = "users"
)

type Record struct {
	SID       string `json:"sid"`
	Session   uint32 `json:"session"`
	LogonTime int64  `json:"logon_time,omitempty"`
}

func ValidSID(sid string) bool {
	parts, ok := strings.CutPrefix(sid, "S-1-")
	if !ok || parts == "" {
		return false
	}
	for part := range strings.SplitSeq(parts, "-") {
		if part == "" || len(part) > 10 || strings.Trim(part, "0123456789") != "" {
			return false
		}
	}
	return true
}

func ValidUID(uid string) bool {
	if uid == "" || len(uid) > 10 || strings.Trim(uid, "0123456789") != "" || (uid[0] == '0' && uid != "0") {
		return false
	}
	number, err := strconv.ParseUint(uid, 10, 32)
	return err == nil && number != math.MaxUint32
}

func Home(root, sid string) string {
	return filepath.Join(root, usersDir, sid)
}

func LoadRecord(root string) (Record, bool, error) {
	raw, err := os.ReadFile(filepath.Join(root, recordFile))
	if errors.Is(err, fs.ErrNotExist) {
		return Record{}, false, nil
	}
	if err != nil {
		return Record{}, false, err
	}
	var record Record
	if err := json.Unmarshal(raw, &record); err != nil {
		return Record{}, false, fmt.Errorf("%s: %w", recordFile, err)
	}
	if !validUserID(record.SID) {
		return Record{}, false, fmt.Errorf("%s: %q is not a user ID", recordFile, record.SID)
	}
	return record, true, nil
}

func SaveRecord(root string, record Record) error {
	raw, err := json.Marshal(record)
	if err != nil {
		return err
	}
	return writeFile(filepath.Join(root, recordFile), raw)
}

func RemoveRecord(root string) error {
	if err := os.Remove(filepath.Join(root, recordFile)); err != nil && !errors.Is(err, fs.ErrNotExist) {
		return err
	}
	return nil
}

func writeFile(path string, data []byte) error {
	temporary, err := os.CreateTemp(filepath.Dir(path), "."+filepath.Base(path)+".*")
	if err != nil {
		return err
	}
	defer os.Remove(temporary.Name())
	_, err = temporary.Write(data)
	if err == nil {
		err = temporary.Sync()
	}
	if closeErr := temporary.Close(); err == nil {
		err = closeErr
	}
	if err != nil {
		return err
	}
	return replaceFile(temporary.Name(), path)
}
