const { app, BrowserWindow } = require('electron');
app.whenReady().then(() => {
  const w = new BrowserWindow({ width: 900, height: 700, title: 'probe-cost' });
  w.webContents.on('console-message', (e, level, msg) => console.log(e && e.message !== undefined ? e.message : msg));
  w.loadFile('/tmp/probe/cost.html');
});
app.on('window-all-closed', () => app.quit());
