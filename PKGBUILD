# Maintainer: faris0x <farisalfarhan@icloud.com>
# Contributor: faris0x <farisalfarhan@icloud.com>
#
# This packaging still describes μT 1.1.0. It is rewritten for 2.0.0 in
# phase 9 of the v2 plan.

pkgname=mut
pkgver=1.1.0
pkgrel=1
pkgdesc="Terminal-based LaTeX editor with pdflatex build and Zathura preview"
arch=('x86_64')
url="https://github.com/faris0x/muT"
license=('AGPL-3.0-only')
depends=(
  'texlive-core'
  'zathura'
  'zathura-pdf-poppler'
)
makedepends=('cargo' 'gcc')
source=("muT-$pkgver.tar.gz::https://github.com/faris0x/muT/archive/v$pkgver.tar.gz")
sha256sums=('2f294cd39f9dc00eb06c9532f8cc41f9f488a051128ee5f1d1e1e91b88a7de11')
validpgpkeys=()

prepare() {
  cd "$srcdir/muT-$pkgver"
}

build() {
  cd "$srcdir/muT-$pkgver"
  cargo build --release --locked
}

package() {
  cd "$srcdir/muT-$pkgver"

  # Binary
  install -Dm755 target/release/mut "$pkgdir/usr/bin/mut"

  # Desktop entry
  install -Dm644 resources/mut.desktop "$pkgdir/usr/share/applications/mut.desktop"

  # Icon
  install -Dm644 resources/mut.svg "$pkgdir/usr/share/icons/hicolor/scalable/apps/mut.svg"

  # Man page
  install -Dm644 resources/mut.1 "$pkgdir/usr/share/man/man1/mut.1"

  # Shell completions (optional, bash)
  install -Dm644 resources/completions/mut.bash "$pkgdir/usr/share/bash-completion/completions/mut" 2>/dev/null || true
}
