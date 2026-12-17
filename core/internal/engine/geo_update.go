package engine

import (
	"context"
	"encoding/json"
	"errors"
	"net"
	"net/http"
	"os"
	"time"

	"github.com/metacubex/mihomo/component/dialer"
	geo "github.com/metacubex/mihomo/component/geodata"
	"github.com/metacubex/mihomo/component/mmdb"
	"github.com/metacubex/mihomo/component/resolver"
	"github.com/metacubex/mihomo/tunnel"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/geodata"
)

const geoRefresh = 24 * time.Hour

type geoStatus struct {
	State    string `json:"state"`
	Age      *int64 `json:"age_seconds,omitempty"`
	Reason   string `json:"reason,omitempty"`
	modified time.Time
}

func (e *Engine) geoDiagnostic() *controlpb.Error {
	snapshot := make(map[string]geoStatus, len(e.geoStatus))
	for name, status := range e.geoStatus {
		if !status.modified.IsZero() {
			age := max(int64(0), int64(time.Since(status.modified).Seconds()))
			status.Age = &age
		}
		snapshot[name] = status
	}
	data, _ := json.Marshal(snapshot)
	return &controlpb.Error{Code: "geo_status", Message: string(data)}
}

func directGeoClient() *http.Client {
	transport := &http.Transport{DisableKeepAlives: true}
	transport.DialContext = func(ctx context.Context, network, address string) (net.Conn, error) {
		return dialer.DialContext(ctx, network, address, dialer.WithResolver(resolver.SystemResolver.Load()))
	}
	return &http.Client{Transport: transport, CheckRedirect: func(request *http.Request, via []*http.Request) error {
		if len(via) != 1 || via[0].URL.Host != "github.com" || request.URL.Scheme != "https" || request.URL.Host != "release-assets.githubusercontent.com" {
			return errors.New("unexpected GEO redirect")
		}
		return nil
	}}
}

func (e *Engine) stopGeo() {
	if e.geoCancel != nil {
		e.geoCancel()
		e.geoCancel = nil
	}
	e.mu.Lock()
	e.geoStatus = nil
	e.mu.Unlock()
}

func (e *Engine) startGeo(admitted *admittedConfig) {
	used := geo.Usage()
	dat := admitted.cfg.General.GeodataMode
	if used.Site != admitted.geoBefore.Site {
		admitted.files.need("GEOSITE", dat)
	}
	if used.IP != admitted.geoBefore.IP {
		admitted.files.need("GEOIP", dat)
	}
	if used.ASN != admitted.geoBefore.ASN {
		admitted.files.need("IP-ASN", dat)
	}
	if len(admitted.files) == 0 {
		return
	}
	ctx, cancel := context.WithCancel(context.Background())
	e.geoCancel = cancel
	if e.geoClient == nil {
		e.geoClient = directGeoClient()
	}
	downloader := geodata.Downloader{Client: e.geoClient, Stall: 15 * time.Second, Timeout: 5 * time.Minute}
	e.mu.Lock()
	defer e.mu.Unlock()
	e.geoStatus = make(map[string]geoStatus)
	for _, file := range admitted.files {
		status := geoStatus{State: "pending"}
		if !file.modified.IsZero() {
			status = geoStatus{State: "ready", modified: file.modified}
		}
		e.geoStatus[file.name] = status
		go e.watchGeo(ctx, downloader, file, admitted.prepared)
	}
}

func (e *Engine) watchGeo(ctx context.Context, downloader geodata.Downloader, file geoFile, prepared *admission.Prepared) {
	delay := min(geoRefresh, time.Until(file.modified.Add(geoRefresh)))
	for {
		select {
		case <-ctx.Done():
			return
		case <-time.After(delay):
		}
		err := downloader.Download(ctx, file.remote, file.path, func(attempt context.Context, path string) error {
			e.lifecycle.Lock()
			defer e.lifecycle.Unlock()
			if attempt.Err() != nil {
				return attempt.Err()
			}
			return installGeo(attempt, file, path)
		})
		e.lifecycle.Lock()
		if ctx.Err() != nil {
			e.lifecycle.Unlock()
			return
		}
		status := geoStatus{State: "ready", modified: file.modified}
		delay = geoRefresh
		if err != nil {
			status.State = "failed"
			status.Reason = err.Error()
			delay = 15 * time.Minute
		} else if file.modified.IsZero() && e.activateGeo(prepared) != nil {
			status.State = "failed"
			status.Reason = "could not activate GEO rules"
			delay = 15 * time.Minute
		} else {
			file.modified = time.Now()
			status.modified = file.modified
		}
		e.mu.Lock()
		e.geoStatus[file.name] = status
		e.mu.Unlock()
		e.lifecycle.Unlock()
	}
}

func (e *Engine) activateGeo(prepared *admission.Prepared) error {
	admitted, err := parsePrepared(prepared)
	if err != nil {
		return err
	}
	if err = e.prepareTUN(admitted.cfg); err != nil {
		return err
	}
	admitted.cfg.General.Mode = tunnel.Mode()
	e.applyRuntime(admitted)
	return checkApplied(admitted.cfg)
}

func installGeo(ctx context.Context, file geoFile, path string) error {
	data, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	persist := func() error {
		if ctx.Err() != nil {
			return ctx.Err()
		}
		return os.Rename(path, file.path)
	}
	switch file.name {
	case "geoip.metadb":
		return mmdb.InstallIP(data, persist)
	case "ASN.mmdb":
		return mmdb.InstallASN(data, persist)
	}
	if err = validateDAT(file.name, data); err != nil {
		return err
	}
	if err = persist(); err != nil {
		return err
	}
	if file.name == "GeoSite.dat" {
		geo.ClearGeoSiteCache()
	} else {
		geo.ClearGeoIPCache()
	}
	return nil
}

func validateDAT(name string, data []byte) error {
	loader, err := geo.GetGeoDataLoader("standard")
	if err != nil {
		return err
	}
	if name == "GeoSite.dat" {
		sites, err := loader.LoadSiteByBytes(data, "cn")
		if err != nil || len(sites) == 0 {
			return errors.New("invalid GeoSite database")
		}
	} else {
		ips, err := loader.LoadIPByBytes(data, "cn")
		if err != nil || len(ips) == 0 {
			return errors.New("invalid GeoIP database")
		}
	}
	return nil
}
