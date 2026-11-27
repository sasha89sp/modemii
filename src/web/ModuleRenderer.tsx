import { CallsModule } from './modules/CallsModule';
import { ContactsModule } from './modules/ContactsModule';
import { MultimodemModule } from './modules/MultimodemModule';
import { NetworkModule } from './modules/NetworkModule';
import { ProfilerModule } from './modules/ProfilerModule';
import { ScenariosModule } from './modules/ScenariosModule';
import { SettingsModule } from './modules/SettingsModule';
import { SmsModule } from './modules/SmsModule';
import { TerminalModule } from './modules/TerminalModule';
import { UssdModule } from './modules/UssdModule';
import { WebDavModule } from './modules/WebDavModule';
import { WorkspaceBuilderModule } from './modules/WorkspaceBuilderModule';
import type { ModuleId } from './types';

/**
 * Single Source of Truth renderer: the exact same full-featured module component
 * renders in the main viewport, inside detached floating windows (↗), and inside
 * Workspace Builder cells.
 */
export function ModuleRenderer({ moduleId }: { moduleId: ModuleId }) {
  switch (moduleId) {
    case 'dashboard':
      return <NetworkModule />;
    case 'multimodem':
      return <MultimodemModule />;
    case 'sms':
      return <SmsModule />;
    case 'ussd':
      return <UssdModule />;
    case 'calls':
      return <CallsModule />;
    case 'scenarios':
      return <ScenariosModule />;
    case 'contacts':
      return <ContactsModule />;
    case 'terminal':
      return <TerminalModule />;
    case 'profiler':
      return <ProfilerModule />;
    case 'webdav':
      return <WebDavModule />;
    case 'settings':
      return <SettingsModule />;
    case 'builder':
      return <WorkspaceBuilderModule />;
    default:
      return null;
  }
}
