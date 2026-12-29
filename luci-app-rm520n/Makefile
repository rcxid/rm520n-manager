include $(TOPDIR)/rules.mk

PKG_NAME:=luci-app-rm520n
PKG_VERSION:=2.1.1
PKG_RELEASE:=1

PKG_LICENSE:=MIT
PKG_MAINTAINER:=rm520n-manager

include $(INCLUDE_DIR)/package.mk

define Package/luci-app-rm520n
  SECTION:=luci
  CATEGORY:=LuCI
  SUBMENU:=3. Applications
  TITLE:=LuCI support for Quectel RM520N-GL 5G modem manager
  DEPENDS:=+luci-base +rm520nctl
  PKGARCH:=all
endef

define Package/luci-app-rm520n/description
  Native JavaScript LuCI frontend for managing Quectel RM520N-GL 5G modems
  via the rm520nctl daemon and ucode rpcd bridge.
endef

define Build/Compile
endef

define Package/luci-app-rm520n/install
	$(INSTALL_DIR) $(1)/www
	$(CP) ./htdocs/* $(1)/www/

	$(INSTALL_DIR) $(1)/usr/share/luci/menu.d
	$(INSTALL_DATA) ./root/usr/share/luci/menu.d/luci-app-rm520n.json $(1)/usr/share/luci/menu.d/luci-app-rm520n.json

	$(INSTALL_DIR) $(1)/usr/share/rpcd/acl.d
	$(INSTALL_DATA) ./root/usr/share/rpcd/acl.d/luci-app-rm520n.json $(1)/usr/share/rpcd/acl.d/luci-app-rm520n.json
endef

$(eval $(call BuildPackage,luci-app-rm520n))
