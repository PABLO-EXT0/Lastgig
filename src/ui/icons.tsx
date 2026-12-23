const PATHS = {
  home: <path d="M4 11 12 4l8 7v9h-5v-6H9v6H4z" />,
  apps: <path d="M4 5h16M4 12h11M4 19h7" />,
  check: <path d="M4 8h13l-4-4M20 16H7l4 4" />,
  rules: <><path d="M12 4v9M12 17.5v1.5" /><path d="M4 20 12 3l8 17z" /></>,
  setup: <><path d="M5 7h14M5 17h14" /><circle cx="9" cy="7" r="2.6" /><circle cx="15" cy="17" r="2.6" /></>,
};
export type Tab = keyof typeof PATHS;
export const TABS: [Tab, string][] = [["home", "Home"], ["apps", "Apps"], ["check", "File check"], ["rules", "Rules"], ["setup", "Setup"]];

export const Icon = ({ name }: { name: Tab }) => <svg className="ic" viewBox="0 0 24 24" aria-hidden="true">{PATHS[name]}</svg>;
