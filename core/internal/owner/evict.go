package owner

import (
	"fmt"

	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/peer"
)

func (s *Service) evict(caller peer.Identity, stop func() error) error {
	s.mu.Lock()
	switch {
	case s.closed, s.restarting:
		s.mu.Unlock()
		return control.ErrRestarting
	case s.owner == nil || !s.running():
		s.mu.Unlock()
		return nil
	}
	former := s.owner.SID
	s.mu.Unlock()
	if err := stop(); err != nil {
		return fmt.Errorf("stop the other user's tunnel: %w", err)
	}
	if err := s.Stopped(); err != nil {
		s.log.Warn("restore the former owner's proxy settings", "error", err)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.closed || s.restarting {
		return control.ErrRestarting
	}
	if err := RemoveRecord(s.root); err != nil {
		return fmt.Errorf("forget the owner: %w", err)
	}
	s.log.Info("an administrator ended the owner's claim; restarting with no owner", "from", former, "by", caller.UserID)
	s.cancelPowerLocked()
	s.owner, s.restarting = nil, true
	s.platform.Restart()
	return control.ErrRestarting
}
