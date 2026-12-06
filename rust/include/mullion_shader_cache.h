/* The store of converted shaders (src/winemetal/unix/shader-cache, Rust), behind cache.c's CacheReader and CacheWriter.
 * Paths are absolute and their folders exist (cache.c's resolve_cache_dir); a store's file is the path with the
 * version before its extension ("shaders_400.db" at 7: "shaders_400.v7.db"). */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct Reader MullionCacheReader;
typedef struct Writer MullionCacheWriter;

/* NULL when the store cannot be read (no file, or no table of this version). Lookups may run on any threads at once. */
MullionCacheReader *mullion_cache_reader_open(const char *path, uint64_t version);
/* true on a hit, with the value in *value and *length, freed with mullion_cache_free */
bool mullion_cache_reader_get(const MullionCacheReader *reader, const uint8_t *key, size_t key_length, uint8_t **value,
                              size_t *length);
void mullion_cache_free(uint8_t *value, size_t length);
/* with no lookup on it running */
void mullion_cache_reader_close(MullionCacheReader *reader);

/* creates the store and removes those of older versions; NULL on failure */
const MullionCacheWriter *mullion_cache_writer_open(const char *path, uint64_t version);
/* copies both and queues the write (a NULL value removes the key) on the one write thread, in order */
void mullion_cache_writer_set(const MullionCacheWriter *writer, const uint8_t *key, size_t key_length,
                              const uint8_t *value, size_t length);
/* queued writes keep the writer until they have run */
void mullion_cache_writer_close(const MullionCacheWriter *writer);
/* waits for the writes queued so far; also runs at exit */
void mullion_cache_flush(void);

/* removes the stores beside stem ("…/shaders_400.") of versions older than kept's */
void mullion_cache_remove_other_versions(const char *stem, const char *kept);

/* Metal's own cache folder (an absolute path that exists), once Metal uses it: holds its lock ("mullion.lock") shared
 * for the process's life, removes the working folders ("gpuarchiver-*") ended processes left in it, and at most once
 * a day holds all programs' folders to MULLION_METAL_CACHE_LIMIT MB, emptying those launched longest ago
 * (rust/shader-cache/src/metal_cache.rs) */
void mullion_metal_cache_upkeep(const char *cache);

#ifdef __cplusplus
}
#endif
