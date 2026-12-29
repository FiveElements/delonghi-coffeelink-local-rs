import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { CheckboxInput } from '@astryxdesign/core/CheckboxInput';
import { Divider } from '@astryxdesign/core/Divider';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { VStack } from '@astryxdesign/core/VStack';
import { useState } from 'react';

import { Fenetre } from '../grains/Fenetre';
import type { Rapport, Resume } from './donnees';

export interface Compte {
    email: string;
    password: string;
    remember: boolean;
}

interface Props {
    machine: Resume;
    /** La session du compte est mémorisée : le mot de passe n'est plus nécessaire. */
    session: boolean;
    /** Une action est en cours : une seule à la fois. */
    occupe: boolean;
    rapport: Rapport | null;
    onFermer: () => void;
    onRenommer: (nom: string) => void;
    onAdresse: (ip: string) => void;
    onOublierAdresse: () => void;
    onCle: (compte: Compte) => Promise<void>;
    onOublierCle: () => void;
}

/** Les réglages d'une machine, dans l'ordre où ils dépendent l'un de l'autre : l'adresse, puis la clé. */
export function Configuration(p: Props) {
    const { machine: m, occupe } = p;
    const [nom, setNom] = useState(m.custom ?? '');
    const [ip, setIp] = useState(m.ip ?? '');
    const nomIntact = nom.trim() === (m.custom ?? '');
    const ipPrete = ip.trim() !== '' && !m.envForced.ip;

    return (
        <Fenetre
            titre={`Configurer ${m.label}`}
            sousTitre="Rien ici n'est écrit dans la machine."
            erreur={p.rapport?.status === 'error' ? (p.rapport.description ?? p.rapport.title) : null}
            onFermer={p.onFermer}
            actions={<Button label="Fermer" onClick={p.onFermer} />}
        >
            {p.rapport && p.rapport.status !== 'error' && <Banner {...p.rapport} />}
            <VStack gap={3}>
                <TextInput
                    label="Nom de la machine"
                    description="Vide : celui de son modèle, sinon son identifiant."
                    value={nom}
                    placeholder={m.label}
                    onChange={setNom}
                    onEnter={() => !nomIntact && !occupe && p.onRenommer(nom)}
                    width="100%"
                />
                <HStack gap={2} wrap="wrap">
                    <Button label="Renommer" isDisabled={nomIntact || occupe} onClick={() => p.onRenommer(nom)} />
                </HStack>
            </VStack>
            <Divider />
            <VStack gap={3}>
                <TextInput
                    label="Adresse de la machine"
                    description="IPv4 ou nom d'hôte, sans schéma ni port. En changer annule ce qui était demandé à la machine."
                    value={ip}
                    placeholder="192.168.1.42"
                    onChange={setIp}
                    onEnter={() => ipPrete && !occupe && p.onAdresse(ip)}
                    isDisabled={m.envForced.ip}
                    disabledMessage="MACHINE_IP l'impose dans l'environnement du serveur."
                    inputMode="url"
                    autoComplete="off"
                    autoCapitalize="none"
                    hasAutoCorrect={false}
                    hasSpellCheck={false}
                    width="100%"
                />
                <HStack gap={2} wrap="wrap">
                    <Button
                        label="Enregistrer et tester"
                        variant={m.ip ? 'secondary' : 'primary'}
                        isDisabled={!ipPrete || occupe}
                        onClick={() => p.onAdresse(ip)}
                    />
                    {m.ipCachedAt !== null && (
                        <Button
                            label="Oublier l'adresse"
                            variant="ghost"
                            isDisabled={occupe}
                            onClick={p.onOublierAdresse}
                        />
                    )}
                </HStack>
            </VStack>
            <Divider />
            <Cle {...p} />
        </Fenetre>
    );
}

/** Pourquoi la clé ne peut pas être demandée, ou `null`. */
function empechement({ envForced, ip, dsn }: Resume): string | null {
    if (envForced.lanKey) return "LANIP_KEY l'impose dans l'environnement du serveur.";
    if (!ip && !dsn) return "Renseigner d'abord l'adresse : le numéro de série de la machine se lit au même moment.";
    return null;
}

function Cle({ machine: m, session, occupe, onCle, onOublierCle }: Props) {
    const [email, setEmail] = useState('');
    const [password, setPassword] = useState('');
    const [remember, setRemember] = useState(false);
    const [visible, setVisible] = useState(false);
    const empeche = empechement(m);
    const complet = email.trim() !== '' && password !== '';
    const vide = email.trim() === '' && password === '';
    const pret = (complet || (session && vide)) && empeche === null && !occupe;

    /** Quelle que soit la réponse, le mot de passe ne reste pas à l'écran. */
    async function demander() {
        try {
            await onCle({ email, password, remember });
        } finally {
            setPassword('');
            setVisible(false);
        }
    }

    return (
        <VStack gap={3}>
            <VStack gap={1}>
                <Heading level={3}>Clé LAN</Heading>
                <Text color="secondary">
                    {m.lanKeySet ? `Présente (numéro ${m.lanKeyId ?? 'inconnu'}).` : 'Absente.'} Elle chiffre les
                    échanges avec la machine, et ne se trouve que dans le compte De'Longhi de son propriétaire.
                </Text>
            </VStack>
            {empeche ? (
                <Text>{empeche}</Text>
            ) : (
                <>
                    {session && (
                        <Text>La session du compte est mémorisée : e-mail et mot de passe sont facultatifs.</Text>
                    )}
                    <TextInput
                        label="E-mail du compte De'Longhi"
                        type="email"
                        autoComplete="username"
                        value={email}
                        onChange={setEmail}
                        width="100%"
                    />
                    <TextInput
                        label="Mot de passe du compte"
                        description="Transmis à De'Longhi par ce serveur, jamais enregistré ni journalisé."
                        type={visible ? 'text' : 'password'}
                        autoComplete="current-password"
                        autoCapitalize="none"
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                        value={password}
                        onChange={setPassword}
                        onEnter={() => pret && void demander()}
                        width="100%"
                    />
                    <CheckboxInput label="Afficher le mot de passe" value={visible} onChange={setVisible} />
                    <CheckboxInput
                        label="Mémoriser la session du compte"
                        description="Évite de redonner le mot de passe, au prix d'un jeton de compte gardé dans la base de ce serveur. Vaut pour toutes les machines."
                        value={remember}
                        onChange={setRemember}
                    />
                </>
            )}
            <HStack gap={2} wrap="wrap">
                {!empeche && (
                    <Button
                        label="Récupérer la clé"
                        variant={m.lanKeySet ? 'secondary' : 'primary'}
                        isLoading={occupe}
                        isDisabled={!pret}
                        onClick={() => void demander()}
                    />
                )}
                {m.lanKeyCachedAt !== null && (
                    <Button label="Oublier la clé" variant="ghost" isDisabled={occupe} onClick={onOublierCle} />
                )}
            </HStack>
        </VStack>
    );
}
