# Maintainer: Praveen <praveen@local>
pkgname=agym-git
pkgver=0.1.0
pkgrel=1
pkgdesc="Instant multi-account switcher for Antigravity CLI (agy)"
arch=('x86_64' 'aarch64')
url="https://github.com/Praveensenpai/agym"
license=('MIT')
depends=('gcc-libs' 'openssl')
makedepends=('cargo' 'git' 'pkg-config')
provides=('agym')
conflicts=('agym')
source=("git+https://github.com/Praveensenpai/agym.git")
sha256sums=('SKIP')

pkgver() {
  cd "$srcdir/${pkgname%-git}" 2>/dev/null || cd "$srcdir"
  git describe --long --tags 2>/dev/null | sed 's/^v//;s/\([^-]*-g\)/r\1/;s/-/./g' || echo "0.1.0"
}

build() {
  cd "$srcdir/${pkgname%-git}" 2>/dev/null || cd "$srcdir"
  cargo build --release --locked
}

package() {
  cd "$srcdir/${pkgname%-git}" 2>/dev/null || cd "$srcdir"
  install -Dm755 target/release/agym "$pkgdir/usr/bin/agym"
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
