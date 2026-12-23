#!/bin/sh
# Runs the code of the firmware on a computer, against a keyboard made of a few variables.
# SPDX-License-Identifier: GPL-2.0-or-later
set -e
cd "$(dirname "$0")/../.."
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
mkdir "$out/common"
for header in common/rdmctmzt_common action dynamic_keymap eeconfig eeprom nvm_dynamic_keymap nvm_eeprom_eeconfig_internal nvm_via raw_hid via; do
    echo '#include "stub.h"' > "$out/$header.h"
done
echo '#include "fidoo.h"' >> "$out/common/rdmctmzt_common.h"
${CC:-gcc} -std=gnu11 -g -O1 -Wall -Wextra -Wno-unused-parameter -Werror -fsanitize=address,undefined -fno-sanitize-recover=all \
    -DFIDOO_TEST -I "$out" -I firmware/test -I firmware/qk61 -I . firmware/test/fidoo_test.c light/*.c -o "$out/test"
"$out/test"
