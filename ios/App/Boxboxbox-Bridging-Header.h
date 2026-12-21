// The BOXBOXBOX server inside the app (src/ffi.rs, built by build-core.sh).
#include <stdint.h>

/// Starts the server on 127.0.0.1:port. NULL = running, otherwise the error text (boxbox_free).
/// Blocks: not on the main thread.
char *_Nullable boxbox_start(const char *_Nonnull data_dir, uint16_t port, const char *_Nullable tz);
/// Closes the recording and the ports (up to 4 s).
void boxbox_stop(void);
void boxbox_free(char *_Nullable text);
