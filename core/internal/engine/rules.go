package engine

import (
	"github.com/metacubex/mihomo/config"
	"github.com/metacubex/mihomo/tunnel/statistic"

	"github.com/ipevel/MSeek/core/internal/compose"
)

type ruleEntries struct {
	byIndex []string
	byRule  map[ruleKey]string
}

type ruleKey struct{ kind, payload, target string }

func newRuleEntries(composed *compose.Result, lines []string, cfg *config.Config) *ruleEntries {
	byLine := map[string]string{}
	for i, line := range composed.Lines {
		if _, ok := byLine[line]; !ok {
			byLine[line] = composed.Report.Rules[i].EntryId
		}
	}
	if len(lines) != len(cfg.Rules) {
		return nil
	}
	entries := &ruleEntries{byIndex: make([]string, len(lines)), byRule: map[ruleKey]string{}}
	for i, line := range lines {
		entries.byIndex[i] = byLine[line]
		rule := cfg.Rules[i]
		key := ruleKey{rule.RuleType().String(), rule.Payload(), rule.Adapter()}
		if _, ok := entries.byRule[key]; !ok {
			entries.byRule[key] = byLine[line]
		}
	}
	return entries
}

func (r *ruleEntries) index(i int) string {
	if r == nil || i >= len(r.byIndex) {
		return ""
	}
	return r.byIndex[i]
}

func (r *ruleEntries) connection(info *statistic.TrackerInfo) string {
	if r == nil || info.Rule == "" {
		return ""
	}
	target := ""
	if chain := info.Chain; len(chain) > 0 {
		target = chain[len(chain)-1]
	}
	return r.byRule[ruleKey{info.Rule, info.RulePayload, target}]
}

func (e *Engine) setEntries(entries *ruleEntries, ipStack int) {
	e.mu.Lock()
	e.entries, e.ipStack = entries, ipStack
	e.mu.Unlock()
}

func (e *Engine) ruleEntries() (*ruleEntries, int) {
	e.mu.RLock()
	defer e.mu.RUnlock()
	return e.entries, e.ipStack
}
