import { createRouter, createWebHistory } from 'vue-router';
import HomeView from './views/HomeView.vue';
import ProjectView from './views/ProjectView.vue';
import ConflictResolveView from './views/ConflictResolveView.vue';
import DatabaseView from './views/DatabaseView.vue';
import NotFoundView from './views/NotFoundView.vue';

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', name: 'home', component: HomeView },
    { path: '/index.html', redirect: '/' },
    { path: '/projects/:pid', name: 'project', component: ProjectView },
    { path: '/projects/:pid/conflict', name: 'conflictResolve', component: ConflictResolveView },
    { path: '/projects/:pid/databases/:dbId', name: 'database', component: DatabaseView },
    {
      path: '/projects/:pid/databases/:dbId/tables/:tableKey',
      name: 'table',
      component: DatabaseView,
    },
    { path: '/:pathMatch(.*)*', name: 'notFound', component: NotFoundView },
  ],
  scrollBehavior() {
    return { top: 0 };
  },
});
