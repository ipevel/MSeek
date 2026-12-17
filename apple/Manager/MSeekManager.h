#ifndef MSEEK_MANAGER_H
#define MSEEK_MANAGER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef int32_t MSeekManagerResult;
enum {
  MSEEK_MANAGER_OK = 0,
  MSEEK_MANAGER_FAILED = 1,
  MSEEK_MANAGER_TIMED_OUT = 2,
  MSEEK_MANAGER_NOT_CONFIGURED = 3,
  MSEEK_MANAGER_NOT_CONNECTED = 4,
  MSEEK_MANAGER_NEEDS_APPROVAL = 5,
  MSEEK_MANAGER_NEEDS_REBOOT = 6,
  MSEEK_MANAGER_NOT_SIGNED_IN = 7,
  MSEEK_MANAGER_NOT_FOUND = 8,
  MSEEK_MANAGER_QUOTA_EXCEEDED = 9,
  MSEEK_MANAGER_UNREACHABLE = 10,
  MSEEK_MANAGER_BUSY = 11,
  MSEEK_MANAGER_CANCELLED = 12,
};

typedef int32_t MSeekTunnelStatus;
enum {
  MSEEK_TUNNEL_NOT_CONFIGURED = 0,
  MSEEK_TUNNEL_INVALID = 1,
  MSEEK_TUNNEL_DISCONNECTED = 2,
  MSEEK_TUNNEL_CONNECTING = 3,
  MSEEK_TUNNEL_CONNECTED = 4,
  MSEEK_TUNNEL_REASSERTING = 5,
  MSEEK_TUNNEL_DISCONNECTING = 6,
};

typedef int32_t MSeekICloudStatus;
enum {
  MSEEK_ICLOUD_UNSUPPORTED = 0,
  MSEEK_ICLOUD_AVAILABLE = 1,
  MSEEK_ICLOUD_NO_ACCOUNT = 2,
  MSEEK_ICLOUD_RESTRICTED = 3,
  MSEEK_ICLOUD_TEMPORARILY_UNAVAILABLE = 4,
  MSEEK_ICLOUD_COULD_NOT_DETERMINE = 5,
};

MSeekManagerResult mseek_manager_activate(double timeout_seconds, char **error);

MSeekManagerResult mseek_manager_deactivate(double timeout_seconds, char **error);

MSeekManagerResult mseek_manager_configure(bool include_all_networks, char **error);

MSeekManagerResult mseek_manager_start(double timeout_seconds, bool include_all_networks,
                                           char **error);

MSeekManagerResult mseek_manager_stop(double timeout_seconds, char **error);

MSeekManagerResult mseek_manager_status(MSeekTunnelStatus *status, char **error);

MSeekManagerResult mseek_manager_send(const uint8_t *request, size_t request_length,
                                          double timeout_seconds, uint8_t **response,
                                          size_t *response_length, char **error);

MSeekManagerResult mseek_manager_icloud_status(double timeout_seconds,
                                                   MSeekICloudStatus *status, char **error);

MSeekManagerResult mseek_manager_icloud_save(const char *name, const char *info,
                                                 const uint8_t *snapshot, size_t snapshot_length,
                                                 double timeout_seconds, char **error);

MSeekManagerResult mseek_manager_icloud_list(double timeout_seconds, char **list,
                                                 char **error);

MSeekManagerResult mseek_manager_icloud_download(const char *name, double timeout_seconds,
                                                     uint8_t **snapshot, size_t *snapshot_length,
                                                     char **error);

MSeekManagerResult mseek_manager_icloud_delete(const char *name, double timeout_seconds,
                                                   char **error);

void mseek_manager_free(void *pointer);

#ifdef __cplusplus
}
#endif

#endif
