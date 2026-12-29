include $(TOPDIR)/rules.mk

PKG_NAME:=luci-i18n-rm520n-zh-cn
PKG_VERSION:=2.1.1
PKG_RELEASE:=1

PKG_LICENSE:=MIT
PKG_MAINTAINER:=rm520n-manager

include $(INCLUDE_DIR)/package.mk

define Package/luci-i18n-rm520n-zh-cn
  SECTION:=luci
  CATEGORY:=LuCI
  SUBMENU:=3. Applications
  TITLE:=Translation for luci-app-rm520n - 简体中文 (Chinese Simplified)
  DEPENDS:=+luci-app-rm520n
  PKGARCH:=all
endef

define Package/luci-i18n-rm520n-zh-cn/description
  Simplified Chinese (zh_Hans) translation package for luci-app-rm520n.
  Without this package installed, luci-app-rm520n defaults to English.
endef

define Build/Compile
	mkdir -p $(PKG_BUILD_DIR)
	if command -v po2lmo >/dev/null 2>&1; then \
		po2lmo ./po/zh_Hans/rm520n.po $(PKG_BUILD_DIR)/rm520n.zh-cn.lmo; \
	else \
		python3 ./scripts/po2lmo.py ./po/zh_Hans/rm520n.po $(PKG_BUILD_DIR)/rm520n.zh-cn.lmo; \
	fi
endef

define Package/luci-i18n-rm520n-zh-cn/install
	$(INSTALL_DIR) $(1)/usr/lib/lua/luci/i18n
	$(INSTALL_DATA) $(PKG_BUILD_DIR)/rm520n.zh-cn.lmo $(1)/usr/lib/lua/luci/i18n/rm520n.zh-cn.lmo
endef

$(eval $(call BuildPackage,luci-i18n-rm520n-zh-cn))
