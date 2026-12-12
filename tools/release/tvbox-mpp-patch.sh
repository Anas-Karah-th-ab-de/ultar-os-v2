#!/usr/bin/env bash
# Prepares Rockchip MPP 1.0.8 (commit 7ee7b65e) for the TV box: the parsers it lacks switched off in hal/common, and
# its ION allocator able to hand out cached memory when the decoder asks for it (ULTAR_MPP_CACHED in the
# environment): ultarmppdec then reads each picture through the cache after a cache sync (ION_IOC_SYNC) instead of
# from uncached memory, which held the decoder's thread at a full core on the box.
#
#   tools/release/tvbox-mpp-patch.sh <mpp source tree>
set -euo pipefail
src=${1:?mpp source tree}
grep -q 'HAVE_H265D' "$src/mpp/hal/common/CMakeLists.txt" || sed -i 's/^add_subdirectory(h265)$/if(HAVE_H265D)\nadd_subdirectory(h265)\nendif()/; s/^add_subdirectory(av1)$/if(HAVE_AV1D)\nadd_subdirectory(av1)\nendif()/' \
  "$src/mpp/hal/common/CMakeLists.txt"
f=$src/osal/allocator/allocator_ion.c
# ION_FLAG_CACHED | ION_FLAG_CACHED_NEEDS_SYNC
grep -q 'getenv("ULTAR_MPP_CACHED")' "$f" || perl -0pi -e 's/(ion_alloc\(p->ion_device, info->size, p->alignment, ion_heap_mask,\s*)0, &hnd\);/${1}getenv("ULTAR_MPP_CACHED") ? 3 : 0, &hnd);/' "$f"
grep -q 'getenv("ULTAR_MPP_CACHED")' "$f" || { echo "tvbox-mpp-patch: allocator_ion.c not as expected" >&2; exit 1; }
grep -q '#include <stdlib.h>' "$f" || sed -i '0,/#include/s//#include <stdlib.h>\n#include/' "$f"
