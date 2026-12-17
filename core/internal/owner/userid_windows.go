//go:build windows

package owner

import "github.com/ipevel/MSeek/core/internal/peer"

func validUserID(id string) bool { return ValidSID(id) }

func evicts(peer.Identity) bool { return false }
