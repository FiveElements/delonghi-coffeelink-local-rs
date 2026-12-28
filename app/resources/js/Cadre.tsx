import { AppShell } from '@astryxdesign/core/AppShell';
import { Banner } from '@astryxdesign/core/Banner';
import { Heading } from '@astryxdesign/core/Heading';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon, type IconType } from '@astryxdesign/core/Icon';
import { NavIcon } from '@astryxdesign/core/NavIcon';
import { SideNav, SideNavHeading, SideNavItem, SideNavSection } from '@astryxdesign/core/SideNav';
import { StackItem } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import { Head, Link, usePage } from '@inertiajs/react';
import {
    Bean,
    ChartColumn,
    Coffee,
    Gauge,
    KeyRound,
    Menu,
    Plug,
    Server,
    SlidersHorizontal,
    Users,
    type LucideIcon,
} from 'lucide-react';
import { useState, type ComponentProps, type CSSProperties, type ReactNode } from 'react';

import { ChoixApparence } from './ChoixApparence';

interface Entree {
    href: string;
    label: string;
    icon: LucideIcon;
}

const BOISSONS: Entree = { href: '/boissons', label: 'Boissons', icon: Coffee };
const GRAINS: Entree = { href: '/grains', label: 'Grains', icon: Bean };
const PILOTAGE: Entree = { href: '/', label: 'Pilotage', icon: Gauge };

const PAGES: { titre: string; entrees: Entree[] }[] = [
    { titre: 'Café', entrees: [BOISSONS, GRAINS, { href: '/profils', label: 'Profils', icon: Users }] },
    {
        titre: 'Machine',
        entrees: [
            PILOTAGE,
            { href: '/statistiques', label: 'Statistiques', icon: ChartColumn },
            { href: '/reglages', label: 'Réglages', icon: SlidersHorizontal },
        ],
    },
    {
        titre: 'Serveur',
        entrees: [
            { href: '/machines', label: 'Machines', icon: Plug },
            { href: '/systeme', label: 'Système', icon: Server },
            { href: '/mcp-tokens', label: 'Accès MCP', icon: KeyRound },
        ],
    },
];

/** Ce qu'on fait debout devant la machine, sous le pouce ; le reste est dans le menu. */
const SOUS_LE_POUCE = [BOISSONS, GRAINS, PILOTAGE];

/** Sous ce seuil, téléphone ou tablette tenue droite : barre en bas et menu en tiroir. */
const A_LA_MAIN = '(max-width: 1023.98px)';
export const TELEPHONE = '(max-width: 767.98px)';

/** Au-delà, les lignes deviennent trop longues pour être suivies. */
const LARGEUR_MAX = 1200;

const BARRE: CSSProperties = {
    position: 'sticky',
    insetBlockEnd: 0,
    zIndex: 2,
    background: 'var(--color-background-card)',
    borderBlockStart: 'var(--border-width) solid var(--color-border)',
};

const ONGLET: CSSProperties = {
    display: 'block',
    width: '100%',
    border: 'none',
    background: 'none',
    font: 'inherit',
    textDecoration: 'none',
    cursor: 'pointer',
};

const Lien = (props: ComponentProps<typeof Link>) => <Link viewTransition {...props} />;

function Repere({ icon, label, actif = false }: { icon: IconType; label: string; actif?: boolean }) {
    return (
        <VStack gap={0.5} paddingBlock={2} hAlign="center">
            <Icon icon={icon} size="lg" color={actif ? 'accent' : 'secondary'} />
            <Text type="supporting" weight={actif ? 'bold' : 'medium'} color={actif ? 'accent' : 'secondary'}>
                {label}
            </Text>
        </VStack>
    );
}

function BarreBasse({ chemin, onMenu }: { chemin: string; onMenu: () => void }) {
    return (
        <HStack as="nav" aria-label="Raccourcis" style={BARRE}>
            {SOUS_LE_POUCE.map(({ href, label, icon }) => (
                <StackItem size="fill" key={href}>
                    <Lien href={href} aria-current={href === chemin ? 'page' : undefined} style={ONGLET}>
                        <Repere icon={icon} label={label} actif={href === chemin} />
                    </Lien>
                </StackItem>
            ))}
            <StackItem size="fill">
                <button type="button" aria-haspopup="dialog" onClick={onMenu} style={ONGLET}>
                    <Repere icon={Menu} label="Menu" />
                </button>
            </StackItem>
        </HStack>
    );
}

interface Props {
    titre: string;
    description?: ReactNode;
    /** Voir `useEtat` : un écran figé doit se dire figé. */
    branche: boolean;
    children: ReactNode;
}

/** Ce que toutes les pages ont en commun. */
export function Cadre({ titre, description, branche, children }: Props) {
    const chemin = usePage().url.replace(/\?.*$/, '');
    const aLaMain = useMediaQuery(A_LA_MAIN);
    const telephone = useMediaQuery(TELEPHONE);
    const [menu, setMenu] = useState(false);
    const nav = (
        <SideNav
            header={<SideNavHeading heading="De'Longhi LAN" icon={<NavIcon icon={<Icon icon={Coffee} />} />} />}
            footer={<ChoixApparence />}
        >
            {PAGES.map((section) => (
                <SideNavSection key={section.titre} title={section.titre}>
                    {section.entrees.map((p) => (
                        <SideNavItem key={p.href} {...p} as={Lien} isSelected={p.href === chemin} />
                    ))}
                </SideNavSection>
            ))}
        </SideNav>
    );
    return (
        <AppShell sideNav={nav} mobileNav={{ isOpen: menu, onOpenChange: setMenu, hasToggle: false, breakpoint: 'lg' }}>
            <Head title={titre} />
            <VStack minHeight="100%">
                <StackItem size="fill">
                    <VStack gap={telephone ? 5 : 6} padding={telephone ? 4 : 6} maxWidth={LARGEUR_MAX}>
                        <VStack gap={1}>
                            <Heading level={1}>{titre}</Heading>
                            {description && <Text color="secondary">{description}</Text>}
                        </VStack>
                        {!branche && (
                            <Banner
                                status="warning"
                                title="Liaison avec le serveur perdue : cet écran n'est plus à jour."
                            />
                        )}
                        {children}
                    </VStack>
                </StackItem>
                {aLaMain && <BarreBasse chemin={chemin} onMenu={() => setMenu(true)} />}
            </VStack>
        </AppShell>
    );
}
