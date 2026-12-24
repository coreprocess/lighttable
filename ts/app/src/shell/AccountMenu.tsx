import {
    Avatar,
    Button,
    Menu,
    MenuDivider,
    MenuGroupHeader,
    MenuItem,
    MenuList,
    MenuPopover,
    MenuTrigger,
} from '@fluentui/react-components';
import { LocalLanguageRegular, PersonSwapRegular, PlugConnectedRegular, SignOutRegular } from '@fluentui/react-icons';
import { useNavigate } from 'react-router';
import { useWords } from '../language/LanguageContext.tsx';
import { usePerson } from '../signin/SignInContext.ts';
import { actAs } from '../signin/signIn.ts';

export function AccountMenu() {
    const { me, signIn } = usePerson();
    const { texts, language, choose } = useWords();
    const navigate = useNavigate();
    const others = signIn.people.filter(({ id }) => id !== me.id);
    return (
        <Menu>
            <MenuTrigger disableButtonEnhancement>
                <Button
                    appearance="transparent"
                    shape="circular"
                    aria-label={texts.shell.account(me.name)}
                    icon={<Avatar name={me.name} color="brand" aria-hidden />}
                />
            </MenuTrigger>
            <MenuPopover>
                <MenuList>
                    <MenuGroupHeader>{me.name}</MenuGroupHeader>
                    <MenuItem icon={<PlugConnectedRegular />} onClick={() => navigate('/connect')}>
                        {texts.shell.connect}
                    </MenuItem>
                    <MenuItem
                        icon={<LocalLanguageRegular />}
                        lang={language === 'de' ? 'en' : 'de'}
                        onClick={() => choose(language === 'de' ? 'en' : 'de')}
                    >
                        {texts.otherLanguage}
                    </MenuItem>
                    {signIn.people.length === 0 && (
                        <MenuItem icon={<SignOutRegular />} onClick={() => signIn.signOut()}>
                            {texts.shell.signOut}
                        </MenuItem>
                    )}
                    {others.length > 0 && <MenuDivider />}
                    {others.map(({ id, name }) => (
                        <MenuItem key={id} icon={<PersonSwapRegular />} onClick={() => actAs(id)}>
                            {texts.shell.actAs(name)}
                        </MenuItem>
                    ))}
                </MenuList>
            </MenuPopover>
        </Menu>
    );
}
