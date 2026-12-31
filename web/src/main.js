import { createApp } from 'vue';
import {
  Alert,
  App as AntApp,
  Breadcrumb,
  Button,
  Checkbox,
  ConfigProvider,
  Empty,
  Form,
  Input,
  Modal,
  Radio,
  Select,
  Skeleton,
  Space,
  Table,
  Tabs,
  Tooltip,
} from 'ant-design-vue';
import 'ant-design-vue/dist/reset.css';
import './styles/main.css';
import App from './App.vue';
import { apiGet } from './api';
import { router } from './router';
import { applyServerMeta } from './utils';

const app = createApp(App);

// Register only the Ant Design Vue components used by dbManer so the embedded
// bundle stays small while templates can keep the conventional `a-` prefix.
const components = {
  Alert,
  App: AntApp,
  Breadcrumb,
  Button,
  Checkbox,
  ConfigProvider,
  Empty,
  Form,
  Input,
  Modal,
  Radio,
  Select,
  Skeleton,
  Space,
  Table,
  Tabs,
  Tooltip,
};
for (const [name, component] of Object.entries(components)) {
  const tag = name.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
  app.component(`a-${tag}`, component);
}
app.component('a-breadcrumb-item', Breadcrumb.Item);
app.component('a-form-item', Form.Item);
app.component('a-radio-group', Radio.Group);
app.component('a-radio-button', Radio.Button);
app.component('a-tab-pane', Tabs.TabPane);

apiGet('/api/meta')
  .then(applyServerMeta)
  .catch(() => {
    // Fallback constants in utils.js keep the UI usable if metadata fails.
  })
  .finally(() => {
    app.use(router).mount('#app');
  });
