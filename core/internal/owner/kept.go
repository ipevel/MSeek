package owner

import (
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"time"

	"google.golang.org/protobuf/encoding/protojson"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/sysproxy"
)

const (
	profileFile       = "profile.json"
	stateFile         = "state.json"
	proxyFile         = "proxy.json"
	resumeAttemptFile = "resume-attempt.json"
)

type kept struct{ home string }

func (k kept) resumeInterrupted() bool {
	_, err := os.Stat(k.path(resumeAttemptFile))
	return err == nil
}

func (k kept) markResumeAttempt() error {
	raw, err := json.Marshal(struct {
		StartedAt int64 `json:"started_at_unix_ms"`
	}{time.Now().UnixMilli()})
	if err != nil {
		return err
	}
	return writeFile(k.path(resumeAttemptFile), raw)
}

func (k kept) clearResumeAttempt() error {
	err := os.Remove(k.path(resumeAttemptFile))
	if errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	return err
}

type state struct {
	WasRunning bool `json:"was_running"`
}

func (k kept) path(name string) string { return filepath.Join(k.home, name) }

func (k kept) profile() (*controlpb.StartRequest, error) {
	raw, err := os.ReadFile(k.path(profileFile))
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	start := &controlpb.StartRequest{}
	if err := protojson.Unmarshal(raw, start); err != nil {
		return nil, err
	}
	return start, nil
}

func (k kept) saveProfile(start *controlpb.StartRequest) error {
	raw, err := protojson.Marshal(start)
	if err != nil {
		return err
	}
	return writeFile(k.path(profileFile), raw)
}

func (k kept) wasRunning() bool {
	var saved state
	raw, err := os.ReadFile(k.path(stateFile))
	return err == nil && json.Unmarshal(raw, &saved) == nil && saved.WasRunning
}

func (k kept) setWasRunning(running bool) error {
	raw, err := json.Marshal(state{WasRunning: running})
	if err != nil {
		return err
	}
	return writeFile(k.path(stateFile), raw)
}

func (k kept) previousProxy() (sysproxy.Settings, bool, error) {
	raw, err := os.ReadFile(k.path(proxyFile))
	if errors.Is(err, fs.ErrNotExist) {
		return sysproxy.Settings{}, false, nil
	}
	if err != nil {
		return sysproxy.Settings{}, false, err
	}
	var settings sysproxy.Settings
	if err := json.Unmarshal(raw, &settings); err != nil {
		return sysproxy.Settings{}, false, err
	}
	return settings, true, nil
}

func (k kept) savePreviousProxy(settings sysproxy.Settings) error {
	raw, err := json.Marshal(settings)
	if err != nil {
		return err
	}
	return writeFile(k.path(proxyFile), raw)
}

func (k kept) dropPreviousProxy() error {
	if err := os.Remove(k.path(proxyFile)); err != nil && !errors.Is(err, fs.ErrNotExist) {
		return err
	}
	return nil
}
