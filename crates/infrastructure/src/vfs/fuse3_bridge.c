/*
 * SPDX-FileCopyrightText: 2026 Milu Deer Contributors
 * SPDX-License-Identifier: GPL-3.0-only
 *
 * Thin C bridge wrapping libfuse3's high-level path-based API (FUSE_USE_VERSION 31)
 * for Milu Deer's Linux on-demand sync virtual filesystem.
 */

#define FUSE_USE_VERSION 31

#include <errno.h>
#include <fuse.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <unistd.h>

typedef struct {
    int is_dir;
    uint32_t mode;
    uint64_t size;
    uint64_t blocks;
    int64_t mtime;
    uint32_t nlink;
    uint32_t uid;
    uint32_t gid;
} MiluFuseAttr;

typedef int (*MiluDirEmitFn)(void *ctx, const char *name, int is_dir);

typedef struct {
    int (*getattr)(void *userdata, const char *path, MiluFuseAttr *out_attr);
    int (*readdir)(void *userdata, const char *path, void *emit_ctx, MiluDirEmitFn emit);
    int (*open)(void *userdata, const char *path, int flags, uint32_t pid, uint64_t *out_fh);
    int (*create)(void *userdata, const char *path, int flags, uint64_t *out_fh);
    int (*read)(void *userdata, uint64_t fh, char *buf, size_t size, int64_t offset);
    int (*write)(void *userdata, uint64_t fh, const char *buf, size_t size, int64_t offset);
    int (*truncate)(void *userdata, const char *path, int64_t size, int has_fh, uint64_t fh, uint32_t pid);
    int (*flush)(void *userdata, uint64_t fh);
    int (*release)(void *userdata, uint64_t fh);
    int (*mkdir)(void *userdata, const char *path);
    int (*unlink)(void *userdata, const char *path);
    int (*rmdir)(void *userdata, const char *path);
    int (*rename)(void *userdata, const char *oldpath, const char *newpath, uint32_t pid);
    int (*utimens)(void *userdata, const char *path, int64_t mtime_secs);
    int (*statfs_path)(void *userdata, char *buf, size_t buf_len);
} MiluFuseCallbacks;

typedef struct {
    void *userdata;
    MiluFuseCallbacks cb;
    struct fuse *fuse;
    char *mount_point;
} MiluFuseHandle;

typedef struct {
    void *fuse_buf;
    fuse_fill_dir_t filler;
} MiluReaddirCtx;

static MiluFuseHandle *current_handle(void) {
    struct fuse_context *ctx = fuse_get_context();
    return ctx ? (MiluFuseHandle *)ctx->private_data : NULL;
}

static uint32_t current_pid(void) {
    struct fuse_context *ctx = fuse_get_context();
    return ctx ? (uint32_t)ctx->pid : 0;
}

static int bridge_getattr(const char *path, struct stat *stbuf, struct fuse_file_info *fi) {
    (void)fi;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.getattr) {
        return -ENOSYS;
    }
    memset(stbuf, 0, sizeof(struct stat));
    MiluFuseAttr attr;
    memset(&attr, 0, sizeof(attr));
    int rc = h->cb.getattr(h->userdata, path, &attr);
    if (rc != 0) {
        return rc;
    }
    stbuf->st_mode = (mode_t)attr.mode;
    stbuf->st_nlink = (nlink_t)attr.nlink;
    stbuf->st_size = (off_t)attr.size;
    stbuf->st_blocks = (blkcnt_t)attr.blocks;
    stbuf->st_blksize = 4096;
    stbuf->st_uid = (uid_t)attr.uid;
    stbuf->st_gid = (gid_t)attr.gid;
    stbuf->st_atim.tv_sec = attr.mtime;
    stbuf->st_mtim.tv_sec = attr.mtime;
    stbuf->st_ctim.tv_sec = attr.mtime;
    return 0;
}

static int dir_emit_adapter(void *ctx, const char *name, int is_dir) {
    MiluReaddirCtx *rctx = (MiluReaddirCtx *)ctx;
    struct stat st;
    memset(&st, 0, sizeof(st));
    st.st_mode = is_dir ? (S_IFDIR | 0755) : (S_IFREG | 0644);
    return rctx->filler(rctx->fuse_buf, name, &st, 0, (enum fuse_fill_dir_flags)0);
}

static int bridge_readdir(const char *path,
                          void *buf,
                          fuse_fill_dir_t filler,
                          off_t offset,
                          struct fuse_file_info *fi,
                          enum fuse_readdir_flags flags) {
    (void)offset;
    (void)fi;
    (void)flags;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.readdir) {
        return -ENOSYS;
    }
    filler(buf, ".", NULL, 0, (enum fuse_fill_dir_flags)0);
    filler(buf, "..", NULL, 0, (enum fuse_fill_dir_flags)0);

    MiluReaddirCtx rctx = {.fuse_buf = buf, .filler = filler};
    return h->cb.readdir(h->userdata, path, &rctx, dir_emit_adapter);
}

static int bridge_open(const char *path, struct fuse_file_info *fi) {
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.open) {
        return -ENOSYS;
    }
    uint64_t fh = 0;
    int rc = h->cb.open(h->userdata, path, fi->flags, current_pid(), &fh);
    if (rc == 0) {
        fi->fh = fh;
    }
    return rc;
}

static int bridge_create(const char *path, mode_t mode, struct fuse_file_info *fi) {
    (void)mode;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.create) {
        return -ENOSYS;
    }
    uint64_t fh = 0;
    int rc = h->cb.create(h->userdata, path, fi->flags, &fh);
    if (rc == 0) {
        fi->fh = fh;
    }
    return rc;
}

static int bridge_read(const char *path,
                       char *buf,
                       size_t size,
                       off_t offset,
                       struct fuse_file_info *fi) {
    (void)path;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.read || !fi) {
        return -ENOSYS;
    }
    return h->cb.read(h->userdata, fi->fh, buf, size, (int64_t)offset);
}

static int bridge_write(const char *path,
                        const char *buf,
                        size_t size,
                        off_t offset,
                        struct fuse_file_info *fi) {
    (void)path;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.write || !fi) {
        return -ENOSYS;
    }
    return h->cb.write(h->userdata, fi->fh, buf, size, (int64_t)offset);
}

static int bridge_truncate(const char *path, off_t size, struct fuse_file_info *fi) {
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.truncate) {
        return -ENOSYS;
    }
    return h->cb.truncate(
        h->userdata,
        path,
        (int64_t)size,
        fi != NULL ? 1 : 0,
        fi != NULL ? fi->fh : 0,
        current_pid()
    );
}

static int bridge_flush(const char *path, struct fuse_file_info *fi) {
    (void)path;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.flush || !fi) {
        return 0;
    }
    return h->cb.flush(h->userdata, fi->fh);
}

static int bridge_release(const char *path, struct fuse_file_info *fi) {
    (void)path;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.release || !fi) {
        return 0;
    }
    return h->cb.release(h->userdata, fi->fh);
}

static int bridge_mkdir(const char *path, mode_t mode) {
    (void)mode;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.mkdir) {
        return -ENOSYS;
    }
    return h->cb.mkdir(h->userdata, path);
}

static int bridge_unlink(const char *path) {
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.unlink) {
        return -ENOSYS;
    }
    return h->cb.unlink(h->userdata, path);
}

static int bridge_rmdir(const char *path) {
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.rmdir) {
        return -ENOSYS;
    }
    return h->cb.rmdir(h->userdata, path);
}

static int bridge_rename(const char *from, const char *to, unsigned int flags) {
    (void)flags;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.rename) {
        return -ENOSYS;
    }
    return h->cb.rename(h->userdata, from, to, current_pid());
}

static int bridge_utimens(const char *path, const struct timespec tv[2], struct fuse_file_info *fi) {
    (void)fi;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.utimens) {
        return 0;
    }
    int64_t mtime = (tv != NULL) ? (int64_t)tv[1].tv_sec : 0;
    return h->cb.utimens(h->userdata, path, mtime);
}

static int bridge_statfs(const char *path, struct statvfs *stbuf) {
    (void)path;
    MiluFuseHandle *h = current_handle();
    if (!h || !h->cb.statfs_path) {
        return 0;
    }
    char backing[4096];
    if (h->cb.statfs_path(h->userdata, backing, sizeof(backing)) != 0) {
        return -EIO;
    }
    if (statvfs(backing, stbuf) != 0) {
        return -errno;
    }
    return 0;
}

static void *bridge_init(struct fuse_conn_info *conn, struct fuse_config *cfg) {
    (void)conn;
    if (cfg) {
        cfg->entry_timeout = 1.0;
        cfg->attr_timeout = 1.0;
        cfg->negative_timeout = 0.5;
        cfg->direct_io = 0;
    }
    struct fuse_context *ctx = fuse_get_context();
    return ctx ? ctx->private_data : NULL;
}

static const struct fuse_operations MILU_FUSE_OPS = {
    .init = bridge_init,
    .getattr = bridge_getattr,
    .readdir = bridge_readdir,
    .open = bridge_open,
    .create = bridge_create,
    .read = bridge_read,
    .write = bridge_write,
    .truncate = bridge_truncate,
    .flush = bridge_flush,
    .release = bridge_release,
    .mkdir = bridge_mkdir,
    .unlink = bridge_unlink,
    .rmdir = bridge_rmdir,
    .rename = bridge_rename,
    .utimens = bridge_utimens,
    .statfs = bridge_statfs,
};

MiluFuseHandle *milu_fuse3_create_and_mount(const char *mount_point,
                                            const char *fsname,
                                            void *userdata,
                                            const MiluFuseCallbacks *cb) {
    if (!mount_point || !cb) {
        return NULL;
    }

    MiluFuseHandle *h = (MiluFuseHandle *)calloc(1, sizeof(MiluFuseHandle));
    if (!h) {
        return NULL;
    }
    h->userdata = userdata;
    h->cb = *cb;
    h->mount_point = strdup(mount_point);

    char opt_buf[256];
    snprintf(opt_buf, sizeof(opt_buf), "fsname=%s,subtype=milu-deer", fsname ? fsname : "milu-deer");

    char *argv_raw[] = {"milu-deer", "-o", opt_buf};
    struct fuse_args args = FUSE_ARGS_INIT(3, argv_raw);

    h->fuse = fuse_new(&args, &MILU_FUSE_OPS, sizeof(MILU_FUSE_OPS), h);
    fuse_opt_free_args(&args);
    if (!h->fuse) {
        free(h->mount_point);
        free(h);
        return NULL;
    }

    if (fuse_mount(h->fuse, h->mount_point) != 0) {
        fuse_destroy(h->fuse);
        free(h->mount_point);
        free(h);
        return NULL;
    }

    return h;
}

int milu_fuse3_run_loop(MiluFuseHandle *h) {
    if (!h || !h->fuse) {
        return -1;
    }
    return fuse_loop_mt(h->fuse, 0);
}

void milu_fuse3_signal_exit(MiluFuseHandle *h) {
    if (h && h->fuse) {
        fuse_exit(h->fuse);
    }
}

void milu_fuse3_unmount_and_destroy(MiluFuseHandle *h) {
    if (!h) {
        return;
    }
    if (h->fuse) {
        fuse_unmount(h->fuse);
        fuse_destroy(h->fuse);
        h->fuse = NULL;
    }
    free(h->mount_point);
    free(h);
}
