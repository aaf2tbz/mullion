#import <Foundation/Foundation.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/file.h>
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

// Metal keeps a working folder ("gpuarchiver-" and six digits) in its cache folder for every binary archive that is
// added to, and leaves it there when the archive and its process are gone (macOS 27.3, 1.6 MB each). every process
// holds the cache folder's lock shared for as long as it lives, so one that takes it alone finds only folders of
// processes that ended: those are removed, off this thread. the lock is this process's alone: one it starts (Wine's
// explorer) does not keep it
static void
remove_archive_folders(NSString *cache) {
  int lock = open([cache stringByAppendingPathComponent:@"mullion.lock"].fileSystemRepresentation,
                  O_RDWR | O_CREAT | O_CLOEXEC, 0666);
  if (lock < 0)
    return;
  NSMutableArray<NSString *> *ended = [NSMutableArray array];
  if (!flock(lock, LOCK_EX | LOCK_NB))
    for (NSString *name in [[NSFileManager defaultManager] contentsOfDirectoryAtPath:cache error:nil])
      if ([name hasPrefix:@"gpuarchiver-"])
        [ended addObject:[cache stringByAppendingPathComponent:name]];
  while (flock(lock, LOCK_SH) && errno == EINTR)
    ;
  if (ended.count)
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
      for (NSString *folder in ended)
        [[NSFileManager defaultManager] removeItemAtPath:folder error:nil];
    });
}

// the bytes a folder takes on disk
static uint64_t
folder_bytes(NSString *folder) {
  uint64_t total = 0;
  NSDirectoryEnumerator *walk = [[NSFileManager defaultManager]
                 enumeratorAtURL:[NSURL fileURLWithPath:folder]
      includingPropertiesForKeys:@[ NSURLTotalFileAllocatedSizeKey ]
                         options:0
                    errorHandler:nil];
  for (NSURL *file in walk) {
    NSNumber *size = nil;
    [file getResourceValue:&size forKey:NSURLTotalFileAllocatedSizeKey error:nil];
    total += size.unsignedLongLongValue;
  }
  return total;
}

// each program keeps its Metal cache in a folder of its own ("mullion/<exe>/com.apple.metal"), which grows by every
// pipeline it compiles, and nothing removed a program's once it was no longer played (2.9 GB for one game here). the
// folders of all programs are held to MULLION_METAL_CACHE_LIMIT MB (default 8192; 0: no limit), checked at most once a
// day: past it, the folders of the programs launched longest ago are emptied, off this thread, but never one a running process holds
// (its lock), nor this process's own. a launch is recorded as its lock file's time
static void
limit_cache_folders(NSString *cache) {
  const char *given = getenv("MULLION_METAL_CACHE_LIMIT");
  uint64_t limit = (given && *given ? strtoull(given, NULL, 10) : 8192) << 20;
  NSString *lock_path = [cache stringByAppendingPathComponent:@"mullion.lock"];
  utimes(lock_path.fileSystemRepresentation, NULL);
  if (!limit)
    return;
  NSString *programs = [[cache stringByDeletingLastPathComponent] stringByDeletingLastPathComponent];
  NSString *metal = cache.lastPathComponent;
  if (![programs.lastPathComponent isEqualToString:@"mullion"])
    return; // not the folders dxgi names
  // sizing every program's folder walks thousands of files, CPU time a game or a test pays at its start: once a day
  NSString *stamp = [programs stringByAppendingPathComponent:@".limited"];
  struct stat st;
  if (!stat(stamp.fileSystemRepresentation, &st) && time(NULL) - st.st_mtimespec.tv_sec < 24 * 3600)
    return;
  close(open(stamp.fileSystemRepresentation, O_WRONLY | O_CREAT | O_CLOEXEC, 0666));
  utimes(stamp.fileSystemRepresentation, NULL);
  [cache retain];
  [programs retain];
  [metal retain];
  dispatch_async(dispatch_get_global_queue(QOS_CLASS_BACKGROUND, 0), ^{
    @autoreleasepool {
      NSMutableArray<NSArray *> *folders = [NSMutableArray array]; // [path, last launch, bytes]
      uint64_t total = 0;
      for (NSString *name in [[NSFileManager defaultManager] contentsOfDirectoryAtPath:programs error:nil]) {
        NSString *folder = [[programs stringByAppendingPathComponent:name] stringByAppendingPathComponent:metal];
        BOOL directory = NO;
        if (![[NSFileManager defaultManager] fileExistsAtPath:folder isDirectory:&directory] || !directory)
          continue;
        uint64_t bytes = folder_bytes(folder);
        total += bytes;
        if ([folder isEqualToString:cache])
          continue;
        struct stat st;
        NSString *lock = [folder stringByAppendingPathComponent:@"mullion.lock"];
        double launched = !stat(lock.fileSystemRepresentation, &st) ? st.st_mtimespec.tv_sec
                          : !stat(folder.fileSystemRepresentation, &st) ? st.st_mtimespec.tv_sec : 0;
        [folders addObject:@[ folder, @(launched), @(bytes) ]];
      }
      [folders sortUsingComparator:^NSComparisonResult(NSArray *a, NSArray *b) {
        return [a[1] compare:b[1]];
      }];
      for (NSArray *entry in folders) {
        if (total <= limit)
          break;
        NSString *folder = entry[0];
        int lock = open([folder stringByAppendingPathComponent:@"mullion.lock"].fileSystemRepresentation,
                        O_RDWR | O_CREAT | O_CLOEXEC, 0666);
        if (lock < 0)
          continue;
        // a program that starts meanwhile waits for its folder to be emptied (remove_archive_folders), and keeps it
        if (!flock(lock, LOCK_EX | LOCK_NB)) {
          for (NSString *name in [[NSFileManager defaultManager] contentsOfDirectoryAtPath:folder error:nil])
            if (![name isEqualToString:@"mullion.lock"])
              [[NSFileManager defaultManager] removeItemAtPath:[folder stringByAppendingPathComponent:name] error:nil];
          NSLog(@"[mullion] the Metal caches past %llu MB: emptied %@ (%llu MB)", limit >> 20, folder,
                [entry[2] unsignedLongLongValue] >> 20);
          total -= [entry[2] unsignedLongLongValue];
        }
        close(lock);
      }
    }
    [cache release];
    [programs release];
    [metal release];
  });
}

int
_WMTSetMetalShaderCachePath(void *obj) {
  struct unixcall_setmetalcachepath *params = obj;
  NSString *path = [[NSString alloc] initWithCString:params->path.ptr encoding:NSUTF8StringEncoding];
  NSString *resolved_path = resolve_cache_dir(path, false);
  MTLSetShaderCachePath(resolved_path);
  params->ret_success = [MTLGetShaderCachePath() isEqualToString:resolved_path];
  if (params->ret_success) {
    remove_archive_folders(resolved_path);
    limit_cache_folders(resolved_path);
  }
  [path release];
  return 0;
};

#else

int
WMTSetMetalShaderCachePath(void *obj) {
  struct unixcall_setmetalcachepath *params = obj;
  params->ret_success = 0;
  return 0;
}

#endif
