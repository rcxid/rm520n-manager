include $(TOPDIR)/rules.mk

PKG_NAME:=rm520nctl
PKG_VERSION:=2.1.0
PKG_RELEASE:=1

PKG_LICENSE:=MIT
PKG_MAINTAINER:=rm520n-manager

include $(INCLUDE_DIR)/package.mk

define Package/rm520nctl
  SECTION:=net
  CATEGORY:=Network
  TITLE:=Dedicated Quectel RM520N-GL 5G modem manager daemon and CLI
  DEPENDS:=@(aarch64||TARGET_mediatek_filogic) +kmod-usb-serial-option +rpcd-mod-ucode +ucode-mod-fs +ucode-mod-uci
endef

define Package/rm520nctl/description
  Static Rust daemon and CLI for managing Quectel RM520N-GL 5G modems on
  OpenWrt 25.12 (NRadio C8-668GL), with Unix socket IPC and ucode rpcd bridge.
endef

define Package/rm520nctl/conffiles
/etc/config/rm520nctl
endef

define Build/Compile
	# Prebuilt aarch64-unknown-linux-musl binary can be placed in ./bin/rm520nctl,
	# or compiled with cargo when building inside a Rust-enabled OpenWrt SDK.
	if [ ! -f "$(CURDIR)/bin/rm520nctl" ]; then \
		cargo build --release --offline --target aarch64-unknown-linux-musl --manifest-path "$(CURDIR)/Cargo.toml"; \
		mkdir -p "$(CURDIR)/bin"; \
		cp "$(CURDIR)/target/aarch64-unknown-linux-musl/release/rm520nctl" "$(CURDIR)/bin/rm520nctl"; \
	fi
endef

define Package/rm520nctl/install
	$(INSTALL_DIR) $(1)/usr/bin
	$(INSTALL_BIN) $(CURDIR)/bin/rm520nctl $(1)/usr/bin/rm520nctl

	$(INSTALL_DIR) $(1)/etc/config
	$(INSTALL_CONF) ./files/etc/config/rm520nctl $(1)/etc/config/rm520nctl

	$(INSTALL_DIR) $(1)/etc/init.d
	$(INSTALL_BIN) ./files/etc/init.d/rm520nctl $(1)/etc/init.d/rm520nctl

	$(INSTALL_DIR) $(1)/usr/share/rpcd/ucode
	$(INSTALL_DATA) ./files/usr/share/rpcd/ucode/rm520nctl.uc $(1)/usr/share/rpcd/ucode/rm520nctl.uc

	$(INSTALL_DIR) $(1)/usr/share/rpcd/acl.d
	$(INSTALL_DATA) ./files/usr/share/rpcd/acl.d/rm520nctl.json $(1)/usr/share/rpcd/acl.d/rm520nctl.json
endef

$(eval $(call BuildPackage,rm520nctl))
