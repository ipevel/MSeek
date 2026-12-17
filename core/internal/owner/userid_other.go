//go:build !windows

package owner

import "github.com/ipevel/MSeek/core/internal/peer"

const superuser = "0"

func validUserID(id string) bool { return ValidUID(id) }

func evicts(caller peer.Identity) bool {
	return caller.Administrator && caller.UserID == superuser
}
