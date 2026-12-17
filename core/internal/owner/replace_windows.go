//go:build windows

package owner

import (
	"errors"
	"os"
	"time"

	"golang.org/x/sys/windows"
)

const (
	replaceAttempts = 50
	replaceRetry    = 10 * time.Millisecond
)

func replaceFile(from, to string) error {
	var err error
	for range replaceAttempts {
		if err = os.Rename(from, to); err == nil || !heldOpen(err) {
			return err
		}
		time.Sleep(replaceRetry)
	}
	return err
}

func heldOpen(err error) bool {
	return errors.Is(err, windows.ERROR_ACCESS_DENIED) || errors.Is(err, windows.ERROR_SHARING_VIOLATION)
}
