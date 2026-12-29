<script setup>
import { ConfigProvider, App as AntApp } from 'ant-design-vue';
import zhCN from 'ant-design-vue/es/locale/zh_CN';
import AppLayout from './components/AppLayout.vue';

const theme = {
  token: {
    colorPrimary: '#147a63',
    colorInfo: '#147a63',
    colorSuccess: '#147a63',
    colorWarning: '#b26a00',
    colorError: '#b42318',
    colorBgLayout: '#f4f2ec',
    colorBgContainer: '#ffffff',
    colorBgElevated: '#ffffff',
    colorText: '#14201c',
    colorTextSecondary: '#33423c',
    colorTextTertiary: '#5c6963',
    colorTextQuaternary: '#8b9691',
    colorBorder: '#e3e0d8',
    colorBorderSecondary: '#efede7',
    colorFillAlter: '#faf9f6',
    colorFillSecondary: '#f4f2ec',
    borderRadius: 8,
    borderRadiusLG: 14,
    borderRadiusSM: 6,
    fontFamily:
      '-apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans SC", "Helvetica Neue", Arial, sans-serif',
    fontSize: 14,
    controlHeight: 34,
    boxShadowSecondary: '0 14px 34px -18px rgba(20, 32, 28, 0.28), 0 4px 10px -6px rgba(20, 32, 28, 0.12)',
  },
  components: {
    Table: {
      headerBg: '#faf9f6',
      headerColor: '#5c6963',
      headerSplitColor: '#e3e0d8',
      borderColor: '#efede7',
      rowHoverBg: '#f6faf8',
    },
    Tabs: {
      itemSelectedColor: '#147a63',
      inkBarColor: '#147a63',
      itemHoverColor: '#0c5c4a',
      titleFontSize: 14,
    },
    Modal: {
      contentBg: '#ffffff',
      headerBg: '#ffffff',
    },
    Breadcrumb: {
      itemHoverColor: '#0c5c4a',
    },
    Drawer: {
      colorBgElevated: '#ffffff',
    },
  },
};
</script>

<template>
  <a-config-provider :theme="theme" :locale="zhCN">
    <a-app>
      <AppLayout />
    </a-app>
  </a-config-provider>
</template>
