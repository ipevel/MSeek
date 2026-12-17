package engine

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"runtime/debug"
	"sync"
	"sync/atomic"
	"time"

	geo "github.com/metacubex/mihomo/component/geodata"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/constant/features"
	"github.com/metacubex/mihomo/hub/route"
	"github.com/openweir/subconv/rules"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/routingtemplate"
	"github.com/ipevel/MSeek/core/internal/tunclean"
)

var (
	ErrInvalidConfig   = admission.ErrInvalidConfig
	ErrBusy            = errors.New("the core is applying a configuration")
	ErrNotRunning      = errors.New("the core is not running")
	ErrAlreadyRunning  = errors.New("the core is already running")
	ErrUnsupported     = admission.ErrUnsupported
	ErrInvalidArgument = errors.New("invalid argument")
	ErrApplyFailed     = errors.New("the configuration did not apply")
)

const mihomoModule = "github.com/metacubex/mihomo"

type Options struct {
	HomeDir            string
	Tun                admission.TunMode
	TunFD              int
	IncludeAllNetworks bool
	TemplateHosts      []rules.Host
	TemplateHTTP       *http.Client
	Pins               tunclean.Pins
}

type Engine struct {
	tunMode            admission.TunMode
	home               string
	includeAllNetworks bool
	pins               tunclean.Pins
	template           *routingtemplate.Source
	tun                *hostTUN

	lifecycle sync.RWMutex
	groupURLs sync.Map

	geoCancel context.CancelFunc
	geoClient *http.Client
	geoStatus map[string]geoStatus

	mu         sync.RWMutex
	state      controlpb.RunState
	tunEnabled bool
	startedAt  time.Time
	lastError  error
	closed     bool
	entries    *ruleEntries
	ipStack    int

	tcpMu     sync.Mutex
	tcpDelays map[string]tcpResult

	meshMu     sync.Mutex
	mesh       map[string]*meshOutbound
	meshOrder  []string
	meshStarts sync.WaitGroup
}

var (
	open       atomic.Bool
	homeInUse  string
	coreOnce   sync.Once
	coreVerStr string
)

func New(options Options) (*Engine, error) {
	if !open.CompareAndSwap(false, true) {
		return nil, errors.New("a mihomo engine is already open in this process")
	}
	engine, err := newEngine(options)
	if err != nil {
		open.Store(false)
		return nil, err
	}
	return engine, nil
}

func newEngine(options Options) (*Engine, error) {
	if options.HomeDir == "" {
		return nil, errors.New("engine needs a home directory")
	}
	if options.Pins != (tunclean.Pins{}) {
		if options.Tun != admission.TunOwned {
			return nil, fmt.Errorf("TUN pins are for owned mode, not %v", options.Tun)
		}
		if err := options.Pins.Validate(); err != nil {
			return nil, err
		}
	}
	home, err := filepath.Abs(options.HomeDir)
	if err != nil {
		return nil, err
	}
	if homeInUse != "" && homeInUse != home {
		return nil, fmt.Errorf("mihomo already uses %s in this process; a new home needs a new process", homeInUse)
	}
	if err := os.MkdirAll(home, 0o700); err != nil {
		return nil, err
	}
	route.SetEmbedMode(true)
	geo.SetExternalDownloads(true)
	C.SetHomeDir(home)
	if err := checkPathSandbox(home); err != nil {
		return nil, err
	}
	Version()
	engine := &Engine{
		tunMode:            options.Tun,
		home:               home,
		includeAllNetworks: options.Tun == admission.TunFD && options.IncludeAllNetworks,
		pins:               options.Pins,
		template:           newTemplate(home, options),
		state:              controlpb.RunState_RUN_STATE_STOPPED,
	}
	if options.Tun == admission.TunFD {
		if engine.tun, err = newHostTUN(options.TunFD); err != nil {
			return nil, err
		}
	}
	return engine, nil
}

func checkPathSandbox(home string) error {
	if features.CMFA {
		return errors.New("built with the cmfa tag, which turns mihomo's IsSafePath off")
	}
	if got := C.Path.HomeDir(); got != home {
		return fmt.Errorf("mihomo home is %s, want %s", got, home)
	}
	if paths := C.Path.SafePaths(); len(paths) != 1 {
		return fmt.Errorf("SAFE_PATHS widens mihomo's path sandbox to %v", paths)
	}
	if C.Path.IsSafePath(filepath.Join(filepath.Dir(home), "outside-home")) {
		return errors.New("SKIP_SAFE_PATH_CHECK turns mihomo's path sandbox off")
	}
	if !C.Path.IsSafePath(filepath.Join(home, "providers", "probe")) {
		return errors.New("mihomo's path sandbox rejects its own home directory")
	}
	return nil
}

func Version() string {
	coreOnce.Do(func() {
		coreVerStr = C.Version
		if mod := moduleVersion(); mod != "" && mod != C.Version {
			coreVerStr += "+" + mod
		}
	})
	return coreVerStr
}

func moduleVersion() string {
	if info, ok := debug.ReadBuildInfo(); ok {
		for _, dep := range info.Deps {
			if dep.Path == mihomoModule {
				if dep.Replace != nil {
					dep = dep.Replace
				}
				return dep.Version
			}
		}
	}
	return ""
}

func (e *Engine) Close() error {
	e.lifecycle.Lock()
	defer e.lifecycle.Unlock()
	if e.closed {
		return nil
	}
	if e.State() != controlpb.RunState_RUN_STATE_STOPPED {
		e.teardown()
	}
	e.mu.Lock()
	e.closed = true
	e.state = controlpb.RunState_RUN_STATE_STOPPED
	e.mu.Unlock()
	e.stopGeo()
	open.Store(false)
	return nil
}

func (e *Engine) CoreVersion() string { return coreVerStr }

func newTemplate(home string, options Options) *routingtemplate.Source {
	if len(options.TemplateHosts) == 0 {
		return nil
	}
	return routingtemplate.New(filepath.Join(home, routingtemplate.Dir), options.TemplateHosts, options.TemplateHTTP)
}

func (e *Engine) HomeDir() string { return e.home }

func (e *Engine) State() controlpb.RunState {
	e.mu.RLock()
	defer e.mu.RUnlock()
	return e.state
}

func (e *Engine) running() bool {
	return e.State() == controlpb.RunState_RUN_STATE_RUNNING
}

func (e *Engine) setState(state controlpb.RunState, err error) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.state = state
	e.lastError = err
	if state == controlpb.RunState_RUN_STATE_RUNNING && e.startedAt.IsZero() {
		e.startedAt = time.Now()
	}
	if state != controlpb.RunState_RUN_STATE_RUNNING {
		e.tunEnabled = false
		e.startedAt = time.Time{}
	}
}

func (e *Engine) checkOpen() error {
	e.mu.RLock()
	defer e.mu.RUnlock()
	if e.closed {
		return errors.New("the engine is closed")
	}
	return nil
}
