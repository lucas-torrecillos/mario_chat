export const environment = {
  production: false,
  apiBaseUrl: '/api',
  wsBaseUrl: `${window.location.protocol === 'https:' ? 'wss:' : 'ws:'}//${window.location.host}`,
};