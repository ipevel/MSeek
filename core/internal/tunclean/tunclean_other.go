//go:build !linux

package tunclean

import (
	"errors"
	"fmt"
)

func Clean(pins Pins) error {
	return fmt.Errorf("cleaning up after %s: %w", pins.Device, errors.ErrUnsupported)
}
