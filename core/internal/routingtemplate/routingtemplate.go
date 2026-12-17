package routingtemplate

import (
	"context"
	"errors"
	"net/http"
	"os"
	"path/filepath"
	"sync"
	"time"

	"github.com/openweir/subconv/rules"
)

const (
	RefreshEvery   = 6 * time.Hour
	RetryEvery     = 10 * time.Minute
	RefreshTimeout = 15 * time.Second
	Dir            = "routing-template"
)

type Source struct {
	cache   *dirCache
	online  *rules.Client
	offline *rules.Client

	mu   sync.Mutex
	next time.Time
}

func New(dir string, hosts []rules.Host, client *http.Client) *Source {
	if client == nil {
		client = &http.Client{}
	}
	cache := &dirCache{dir: dir}
	return &Source{
		cache:   cache,
		online:  &rules.Client{HTTP: client, Hosts: hosts, Cache: cache},
		offline: &rules.Client{HTTP: &http.Client{Transport: offline{}}, Hosts: hosts, Cache: cache},
	}
}

func (s *Source) Client() *rules.Client {
	if s == nil {
		return nil
	}
	return s.offline
}

func (s *Source) Refresh() {
	if s == nil {
		return
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if time.Now().Before(s.next) {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), RefreshTimeout)
	defer cancel()
	s.next = time.Now().Add(RetryEvery)
	if t, err := s.online.Template(ctx); err == nil && t.Origin == rules.FromNetwork {
		s.next = time.Now().Add(RefreshEvery)
	}
}

var errOffline = errors.New("the routing template is read from the cache only")

type offline struct{}

func (offline) RoundTrip(*http.Request) (*http.Response, error) { return nil, errOffline }

type dirCache struct {
	dir string
	mu  sync.Mutex
}

func (c *dirCache) Get(key string) ([]byte, bool) {
	if !filepath.IsLocal(key) {
		return nil, false
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	data, err := os.ReadFile(filepath.Join(c.dir, filepath.FromSlash(key)))
	return data, err == nil
}

func (c *dirCache) Put(key string, value []byte) {
	if !filepath.IsLocal(key) {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	path := filepath.Join(c.dir, filepath.FromSlash(key))
	if os.MkdirAll(filepath.Dir(path), 0o755) != nil {
		return
	}
	file, err := os.CreateTemp(filepath.Dir(path), ".put-*")
	if err != nil {
		return
	}
	_, err = file.Write(value)
	if closeErr := file.Close(); err == nil {
		err = closeErr
	}
	if err == nil {
		err = os.Rename(file.Name(), path)
	}
	if err != nil {
		os.Remove(file.Name())
	}
}
