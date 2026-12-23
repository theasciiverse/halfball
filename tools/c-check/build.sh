#!/bin/sh
# Builds the harness from FooBillard++'s own source: tools/c-check/build.sh [checkout] [output dir]
# and records matches for tests/c_match.rs. Without a checkout it clones the
# commit the port was made from.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${2:-$(mktemp -d)}
src=${1:-}
if [ -z "$src" ]; then
    src=$out/foobillardplus
    git clone -q https://github.com/alrusdi/foobillardplus.git "$src"
    git -C "$src" checkout -q 56015e3ed8d995fc8cb5ede0cbc4241b6bcec690
fi
mkdir -p "$out/b/SDL2" "$out/b/GL"
cd "$out/b"
for f in billmove vmath billard aiplayer evaluate_move; do cp "$src/src/$f.c" .; done
cp "$src"/src/*.h "$here/harness.c" .
# the lower left pocket's aiming point (see table.rs)
sed -i 's|walls->hole\[4\].aim = vec_xyz( -TABLE_W/2.0+HOLE1_AIMOFFS, -TABLE_L/2.0-HOLE1_AIMOFFS|walls->hole[4].aim = vec_xyz( -TABLE_W/2.0+HOLE1_AIMOFFS, -TABLE_L/2.0+HOLE1_AIMOFFS|' billard.c
: > SDL2/SDL.h
cat > GL/gl.h <<'H'
typedef float GLfloat; typedef unsigned int GLuint; typedef int GLint; typedef double GLdouble; typedef unsigned int GLenum;
void glPushMatrix(void); void glPopMatrix(void); void glTranslatef(float, float, float); void glScalef(float, float, float);
H
: > GL/glu.h; : > GL/glext.h; : > GL/glx.h; : > config.h
gcc -std=gnu99 -w -O2 -ffp-contract=off -I. *.c -o harness -lm
