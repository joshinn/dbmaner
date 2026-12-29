<script setup>
import { App as AntApp } from 'ant-design-vue';
import { registerToast } from '../toast';
import ProjectModals from './ProjectModals.vue';

const { message } = AntApp.useApp();
registerToast(message);
</script>

<template>
  <router-view />
  <ProjectModals />
</template>
