// Cuts paused programs off from the internet, and leaves the home network.
//
// A socket is marked with its program when that program creates, connects or
// sends on it (and by the helper, which looks through the sockets already
// open). Every packet of a marked socket is then dropped unless the far end is
// at home. A program is named by the file it runs: inode and filesystem.
//
// Nothing is pinned. When the helper goes, however it goes, the kernel closes
// its links and every pause is lifted.
//
// No headers on purpose, as in meter.bpf.c.

typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long long u64;

#define SEC(name) __attribute__((section(name), used))
#define __uint(name, val) int(*name)[val]
#define __type(name, val) typeof(val) *name
#define INLINE static __attribute__((always_inline))

#define BPF_MAP_TYPE_HASH 1
#define BPF_MAP_TYPE_LRU_HASH 9
#define BPF_MAP_TYPE_LPM_TRIE 11
#define BPF_F_NO_PREALLOC 1

static void *(*bpf_map_lookup_elem)(void *map, const void *key) = (void *)1;
static long (*bpf_map_update_elem)(void *map, const void *key, const void *value,
                                   u64 flags) = (void *)2;
static long (*bpf_skb_load_bytes)(const void *skb, u32 offset, void *to, u32 len) = (void *)26;
static u64 (*bpf_get_current_task)(void) = (void *)35;
static u64 (*bpf_get_socket_cookie)(void *ctx) = (void *)46;
static long (*bpf_probe_read_kernel)(void *dst, u32 size, const void *src) = (void *)113;

#pragma clang attribute push(__attribute__((preserve_access_index)), apply_to = record)
struct super_block {
	u32 s_dev;
};
struct inode {
	unsigned long i_ino;
	struct super_block *i_sb;
};
struct file {
	struct inode *f_inode;
};
struct mm_struct {
	struct file *exe_file;
};
struct task_struct {
	struct mm_struct *mm;
};
#pragma clang attribute pop

// Keep in step with `ExeKey` in src/pause.rs.
struct exe {
	u64 ino;
	u64 dev;
};

// The programs to pause. Written by the helper only.
struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 8192);
	__type(key, struct exe);
	__type(value, u8);
} paused SEC(".maps");

// Socket cookie to the program that owns the socket.
struct {
	__uint(type, BPF_MAP_TYPE_LRU_HASH);
	__uint(max_entries, 65536);
	__type(key, u64);
	__type(value, struct exe);
} marked SEC(".maps");

struct prefix4 {
	u32 len;
	u8 addr[4];
};
struct prefix6 {
	u32 len;
	u8 addr[16];
};

struct {
	__uint(type, BPF_MAP_TYPE_LPM_TRIE);
	__uint(max_entries, 1024);
	__uint(map_flags, BPF_F_NO_PREALLOC);
	__type(key, struct prefix4);
	__type(value, u8);
} home4 SEC(".maps");

struct {
	__uint(type, BPF_MAP_TYPE_LPM_TRIE);
	__uint(max_entries, 1024);
	__uint(map_flags, BPF_F_NO_PREALLOC);
	__type(key, struct prefix6);
	__type(value, u8);
} home6 SEC(".maps");

// Marks the socket if the program doing this is paused.
INLINE void mark(void *ctx)
{
	struct task_struct *task = (struct task_struct *)bpf_get_current_task();
	struct mm_struct *mm = 0;
	struct file *file = 0;
	struct inode *inode = 0;
	struct super_block *sb = 0;
	unsigned long ino = 0;
	u32 dev = 0;
	struct exe exe = {};

	if (bpf_probe_read_kernel(&mm, sizeof(mm), &task->mm) || !mm)
		return;
	if (bpf_probe_read_kernel(&file, sizeof(file), &mm->exe_file) || !file)
		return;
	if (bpf_probe_read_kernel(&inode, sizeof(inode), &file->f_inode) || !inode)
		return;
	bpf_probe_read_kernel(&ino, sizeof(ino), &inode->i_ino);
	bpf_probe_read_kernel(&sb, sizeof(sb), &inode->i_sb);
	bpf_probe_read_kernel(&dev, sizeof(dev), &sb->s_dev);
	exe.ino = ino;
	exe.dev = dev;
	if (!bpf_map_lookup_elem(&paused, &exe))
		return;

	u64 cookie = bpf_get_socket_cookie(ctx);
	if (cookie)
		bpf_map_update_elem(&marked, &cookie, &exe, 0);
}

SEC("cgroup/sock_create")
int created(void *ctx)
{
	mark(ctx);
	return 1;
}

SEC("cgroup/connect4")
int connect4(void *ctx)
{
	mark(ctx);
	return 1;
}

SEC("cgroup/connect6")
int connect6(void *ctx)
{
	mark(ctx);
	return 1;
}

SEC("cgroup/sendmsg4")
int sendmsg4(void *ctx)
{
	mark(ctx);
	return 1;
}

SEC("cgroup/sendmsg6")
int sendmsg6(void *ctx)
{
	mark(ctx);
	return 1;
}

// 1 lets the packet through, 0 drops it. `out` picks which address is the far
// end.
INLINE int filter(void *skb, int out)
{
	u64 cookie = bpf_get_socket_cookie(skb);
	if (!cookie)
		return 1;
	struct exe *exe = bpf_map_lookup_elem(&marked, &cookie);
	// Unpausing empties `paused`, which frees the socket at once.
	if (!exe || !bpf_map_lookup_elem(&paused, exe))
		return 1;

	u8 first = 0;
	if (bpf_skb_load_bytes(skb, 0, &first, 1))
		return 0;
	if (first >> 4 == 4) {
		struct prefix4 key = { .len = 32 };
		if (bpf_skb_load_bytes(skb, out ? 16 : 12, key.addr, 4))
			return 0;
		return bpf_map_lookup_elem(&home4, &key) != 0;
	}
	if (first >> 4 == 6) {
		struct prefix6 key = { .len = 128 };
		if (bpf_skb_load_bytes(skb, out ? 24 : 8, key.addr, 16))
			return 0;
		return bpf_map_lookup_elem(&home6, &key) != 0;
	}
	return 0;
}

SEC("cgroup_skb/egress")
int egress(void *skb)
{
	return filter(skb, 1);
}

SEC("cgroup_skb/ingress")
int ingress(void *skb)
{
	return filter(skb, 0);
}

char LICENSE[] SEC("license") = "Dual MIT/GPL";
