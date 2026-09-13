import { useRef, type KeyboardEvent, type ReactElement, type ReactNode } from 'react';
import { Button, makeStyles, tokens } from '@fluentui/react-components';
import {
  Bot24Regular,
  Code24Regular,
  Keyboard24Regular,
  PlugConnected24Regular,
  Settings24Regular,
} from '@fluentui/react-icons';

export const SETTINGS_SECTION_IDS = ['general', 'runtime', 'providers', 'mcp', 'shortcuts'] as const;
export type SettingsSectionId = (typeof SETTINGS_SECTION_IDS)[number];

export interface SettingsSectionLabels {
  navigationLabel: string;
  general: string;
  runtime: string;
  providers: string;
  mcp: string;
  shortcuts: string;
}

export interface SettingsSectionsProps {
  activeSection: SettingsSectionId;
  labels: SettingsSectionLabels;
  onSectionChange: (section: SettingsSectionId) => void;
  children: ReactNode;
}

const useStyles = makeStyles({
  layout: {
    display: 'grid',
    gridTemplateColumns: 'minmax(176px, 220px) minmax(0, 1fr)',
    gap: tokens.spacingHorizontalXXL,
    alignItems: 'start',
    '@media (max-width: 760px)': {
      gridTemplateColumns: 'minmax(0, 1fr)',
      gap: tokens.spacingVerticalL,
    },
  },
  navigation: {
    display: 'grid',
    gap: tokens.spacingVerticalXS,
    padding: tokens.spacingVerticalS,
    borderRadius: tokens.borderRadiusLarge,
    backgroundColor: tokens.colorNeutralBackground2,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    boxShadow: tokens.shadow4,
  },
  tab: {
    width: '100%',
    justifyContent: 'flex-start',
    minHeight: '42px',
  },
  panel: {
    minWidth: 0,
    borderRadius: tokens.borderRadiusLarge,
    backgroundColor: tokens.colorNeutralBackground1,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    boxShadow: tokens.shadow8,
    overflow: 'hidden',
  },
});

const icons: Record<SettingsSectionId, ReactElement> = {
  general: <Settings24Regular aria-hidden="true" />,
  runtime: <Bot24Regular aria-hidden="true" />,
  providers: <PlugConnected24Regular aria-hidden="true" />,
  mcp: <Code24Regular aria-hidden="true" />,
  shortcuts: <Keyboard24Regular aria-hidden="true" />,
};

export function SettingsSections({ activeSection, labels, onSectionChange, children }: SettingsSectionsProps) {
  const classes = useStyles();
  const tabRefs = useRef<Partial<Record<SettingsSectionId, HTMLElement>>>({});
  const sectionLabels: Record<SettingsSectionId, string> = {
    general: labels.general,
    runtime: labels.runtime,
    providers: labels.providers,
    mcp: labels.mcp,
    shortcuts: labels.shortcuts,
  };

  function selectFromKeyboard(event: KeyboardEvent<HTMLButtonElement>, section: SettingsSectionId) {
    const currentIndex = SETTINGS_SECTION_IDS.indexOf(section);
    let nextIndex: number | undefined;

    if (event.key === 'ArrowDown') nextIndex = (currentIndex + 1) % SETTINGS_SECTION_IDS.length;
    if (event.key === 'ArrowUp') nextIndex = (currentIndex - 1 + SETTINGS_SECTION_IDS.length) % SETTINGS_SECTION_IDS.length;
    if (event.key === 'Home') nextIndex = 0;
    if (event.key === 'End') nextIndex = SETTINGS_SECTION_IDS.length - 1;
    if (nextIndex === undefined) return;

    event.preventDefault();
    const nextSection = SETTINGS_SECTION_IDS[nextIndex];
    onSectionChange(nextSection);
    tabRefs.current[nextSection]?.focus();
  }

  return (
    <div className={classes.layout}>
      <nav
        className={classes.navigation}
        role="tablist"
        aria-label={labels.navigationLabel}
        aria-orientation="vertical"
      >
        {SETTINGS_SECTION_IDS.map((section) => (
          <Button
            key={section}
            ref={(element) => { tabRefs.current[section] = element ?? undefined; }}
            id={`settings-tab-${section}`}
            role="tab"
            aria-selected={activeSection === section}
            aria-controls={activeSection === section ? `settings-panel-${section}` : undefined}
            tabIndex={activeSection === section ? 0 : -1}
            appearance={activeSection === section ? 'primary' : 'subtle'}
            className={classes.tab}
            icon={icons[section]}
            onClick={() => onSectionChange(section)}
            onKeyDown={(event) => selectFromKeyboard(event, section)}
          >
            {sectionLabels[section]}
          </Button>
        ))}
      </nav>

      <div
        className={classes.panel}
        id={`settings-panel-${activeSection}`}
        role="tabpanel"
        aria-labelledby={`settings-tab-${activeSection}`}
      >
        {children}
      </div>
    </div>
  );
}
