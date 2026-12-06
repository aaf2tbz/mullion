#import <Foundation/Foundation.h>
#define WINEMETAL_API
#include "../winemetal_thunks.h"
#include "mullion_shader_cache.h"

// the objects the Windows side holds (obj_handle_t): the store itself is shader-cache's (Rust)
@interface CacheReader : NSObject
- (instancetype)initWithPath:(NSString *)path version:(uint64_t)version;
- (dispatch_data_t)get:(NSData *)key;
@end

@interface CacheWriter : NSObject
- (instancetype)initWithPath:(NSString *)path version:(uint64_t)version;
- (void)set:(NSData *)key value:(dispatch_data_t)value;
@end

NSString *
resolve_cache_dir(NSString *path, bool path_is_file) {
  if (![path hasPrefix:@"/"]) {
    char buf[PATH_MAX];
    size_t len = confstr(_CS_DARWIN_USER_CACHE_DIR, buf, sizeof(buf));

    if (!len) {
      return nil;
    }

    NSString *base = [NSString stringWithUTF8String:buf];
    path = [base stringByAppendingPathComponent:path];
  }
  [[NSFileManager defaultManager] createDirectoryAtPath:path_is_file ? [path stringByDeletingLastPathComponent] : path
                            withIntermediateDirectories:YES
                                             attributes:nil
                                                  error:nil];
  return path;
}

@interface CacheReader () {
  MullionCacheReader *_reader;
}
@end

@implementation CacheReader

- (instancetype)initWithPath:(NSString *)path version:(uint64_t)version {
  if ((self = [super init])) {
    NSString *dbPath = resolve_cache_dir(path, true);
    if (!dbPath) {
      NSLog(@"[CacheReader] Failed to resolve cache path");
      [self release];
      return nil;
    }
    _reader = mullion_cache_reader_open([dbPath fileSystemRepresentation], version);
    if (!_reader) {
      [self release];
      return nil;
    }
  }
  return self;
}

- (dispatch_data_t)get:(NSData *)key {
  uint8_t *bytes = NULL;
  size_t length = 0;
  if (!mullion_cache_reader_get(_reader, key.bytes, key.length, &bytes, &length))
    return nil;
  // the caller keeps the value for as long as the function made of it lives: the store's copy is handed over, and
  // freed with the data
  return dispatch_data_create(bytes, length, NULL, ^{
    mullion_cache_free(bytes, length);
  });
}

- (void)dealloc {
  mullion_cache_reader_close(_reader);
  [super dealloc];
}

@end

@interface CacheWriter () {
  const MullionCacheWriter *_writer;
}
@end

@implementation CacheWriter

- (instancetype)initWithPath:(NSString *)path version:(uint64_t)version {
  if ((self = [super init])) {
    NSString *dbPath = resolve_cache_dir(path, true);
    if (!dbPath) {
      NSLog(@"[CacheWriter] Failed to resolve cache path");
      [self release];
      return nil;
    }
    _writer = mullion_cache_writer_open([dbPath fileSystemRepresentation], version);
    if (!_writer) {
      [self release];
      return nil;
    }
  }
  return self;
}

// queued on the store's write thread, so that the thread that converted a shader does not wait for the store
- (void)set:(NSData *)key value:(dispatch_data_t)value {
  const void *bytes = NULL;
  size_t length = 0;
  dispatch_data_t flat = value ? dispatch_data_create_map(value, &bytes, &length) : NULL;
  mullion_cache_writer_set(_writer, key.bytes, key.length, value ? bytes : NULL, length);
  if (flat)
    dispatch_release(flat);
}

- (void)dealloc {
  mullion_cache_writer_close(_writer);
  [super dealloc];
}

@end

int
_CacheReader_alloc_init(void *obj) {
  struct unixcall_cache_alloc_init *params = obj;
  NSString *path = [[NSString alloc] initWithCString:params->path.ptr encoding:NSUTF8StringEncoding];
  params->ret_cache = (obj_handle_t)[[CacheReader alloc] initWithPath:path version:params->version];
  [path release];
  return 0;
}

int
_CacheReader_get(void *obj) {
  struct unixcall_cache_get *params = obj;
  NSMutableData *key = [[NSMutableData alloc] initWithBytes:&params->key_length length:sizeof(params->key_length)];
  [key appendBytes:params->key.ptr length:params->key_length];
  const char *skip = (getenv("MULLION_AIRCONV_SKIP") ?: getenv("DXMT_AIRCONV_SKIP"));
  if (skip)
    [key appendBytes:skip length:strlen(skip)];
  const char *hoist = getenv("MULLION_AIRCONV_HOIST_LOADS");
  if (hoist)
    [key appendBytes:hoist length:strlen(hoist)];
  CacheReader *reader = (CacheReader *)params->cache;
  params->ret_data = (obj_handle_t)[reader get:key];
  [key release];
  return 0;
}

int
_CacheWriter_alloc_init(void *obj) {
  struct unixcall_cache_alloc_init *params = obj;
  NSString *path = [[NSString alloc] initWithCString:params->path.ptr encoding:NSUTF8StringEncoding];
  params->ret_cache = (obj_handle_t)[[CacheWriter alloc] initWithPath:path version:params->version];
  [path release];
  return 0;
}

int
_CacheWriter_set(void *obj) {
  struct unixcall_cache_set *params = obj;
  // airconv reads the Unix environment, which Windows environment changes do not update
  NSMutableData *key = [[NSMutableData alloc] initWithBytes:&params->key_length length:sizeof(params->key_length)];
  [key appendBytes:params->key.ptr length:params->key_length];
  const char *skip = (getenv("MULLION_AIRCONV_SKIP") ?: getenv("DXMT_AIRCONV_SKIP"));
  if (skip)
    [key appendBytes:skip length:strlen(skip)];
  const char *hoist = getenv("MULLION_AIRCONV_HOIST_LOADS");
  if (hoist)
    [key appendBytes:hoist length:strlen(hoist)];
  CacheWriter *writer = (CacheWriter *)params->cache;
  [writer set:key value:(dispatch_data_t)params->value_data];
  [key release];
  return 0;
}

int
_WMTRemoveOtherVersions(void *obj) {
  struct unixcall_remove_other_versions *params = obj;
  // the calling thread may have no pool of its own
  @autoreleasepool {
    NSString *stem = resolve_cache_dir([NSString stringWithUTF8String:params->stem.ptr], true);
    if (stem)
      mullion_cache_remove_other_versions([stem fileSystemRepresentation], params->kept.ptr);
  }
  return 0;
}

#ifndef MULLION_NO_PRIVATE_API

extern void MTLSetShaderCachePath(NSString* path);
extern NSString* MTLGetShaderCachePath();

int
_WMTSetMetalShaderCachePath(void *obj) {
  struct unixcall_setmetalcachepath *params = obj;
  NSString *path = [[NSString alloc] initWithCString:params->path.ptr encoding:NSUTF8StringEncoding];
  NSString *resolved_path = resolve_cache_dir(path, false);
  MTLSetShaderCachePath(resolved_path);
  params->ret_success = [MTLGetShaderCachePath() isEqualToString:resolved_path];
  // the folder's lock, the working folders ended processes left in it, and the limit on all programs' folders
  if (params->ret_success)
    mullion_metal_cache_upkeep([resolved_path fileSystemRepresentation]);
  [path release];
  return 0;
};

#else

int
_WMTSetMetalShaderCachePath(void *obj) {
  struct unixcall_setmetalcachepath *params = obj;
  params->ret_success = 0;
  return 0;
}

#endif
