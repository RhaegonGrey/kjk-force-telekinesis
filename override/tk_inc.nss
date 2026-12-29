// What the impact scripts of the three ranks of Telekinesis share.
//
// The blows of 1, 2 and 3 points only tell the mod's module who was caught
// (`kjk_on_damage`), and the module takes the damage away again. The module
// then rolls the chance for each and lifts it.
//
// Only a script can give a character KOTOR's choke, which holds it and has the
// choking pose. The module tells this script when, with effects on the caster
// that change nothing: an increase of 0 of a skill, the defence or a saving
// throw when the first, second or third target is lifted, and a skill decrease
// when they are thrown or let go.

int HasSign(int nType)
{
    effect e = GetFirstEffect(OBJECT_SELF);
    while (GetIsEffectValid(e))
    {
        if (GetEffectType(e) == nType && GetEffectCreator(e) == OBJECT_SELF && GetEffectSpellId(e) == -1)
            return TRUE;
        e = GetNextEffect(OBJECT_SELF);
    }
    return FALSE;
}

void EndChoke(object oTarget, int nSpell)
{
    effect e = GetFirstEffect(oTarget);
    while (GetIsEffectValid(e))
    {
        if (GetEffectSpellId(e) == nSpell && GetEffectCreator(e) == OBJECT_SELF)
            RemoveEffect(oTarget, e);
        e = GetNextEffect(oTarget);
    }
}

void WaitForThrow(object oTarget, int nSpell, int nLeft)
{
    if (nLeft <= 0 || GetIsDead(oTarget))
        return;
    if (HasSign(EFFECT_TYPE_SKILL_DECREASE))
    {
        EndChoke(oTarget, nSpell);
        return;
    }
    DelayCommand(0.05, WaitForThrow(oTarget, nSpell, nLeft - 1));
}

void WaitForLift(object oTarget, int nSpell, int nSign, int nLeft)
{
    if (nLeft <= 0 || GetIsDead(oTarget))
        return;
    if (HasSign(nSign))
    {
        ApplyEffectToObject(DURATION_TYPE_TEMPORARY, EffectChoke(), oTarget, 4.3);
        WaitForThrow(oTarget, nSpell, 100);
        return;
    }
    DelayCommand(0.05, WaitForLift(oTarget, nSpell, nSign, nLeft - 1));
}

void Catch(object oTarget, int nNumber)
{
    int nSign = EFFECT_TYPE_SKILL_INCREASE;
    if (nNumber == 2) nSign = EFFECT_TYPE_AC_INCREASE;
    if (nNumber == 3) nSign = EFFECT_TYPE_SAVING_THROW_INCREASE;
    SignalEvent(oTarget, EventSpellCastAt(OBJECT_SELF, GetSpellId(), TRUE));
    ApplyEffectToObject(DURATION_TYPE_INSTANT, EffectDamage(nNumber, DAMAGE_TYPE_UNIVERSAL), oTarget);
    DelayCommand(0.05, WaitForLift(oTarget, GetSpellId(), nSign, 20));
}

// The enemy nearest to oTarget, within 5 meters of it, but not oNot.
object NextTo(object oTarget, object oNot)
{
    object oBest = OBJECT_INVALID;
    float fBest = 5.0;
    object o = GetFirstObjectInShape(SHAPE_SPHERE, 5.0, GetLocation(oTarget), FALSE, OBJECT_TYPE_CREATURE);
    while (GetIsObjectValid(o))
    {
        float fFar = GetDistanceBetween(o, oTarget);
        if (o != oTarget && o != oNot && o != OBJECT_SELF && !GetIsDead(o) && GetIsEnemy(o, OBJECT_SELF) && fFar <= fBest)
        {
            oBest = o;
            fBest = fFar;
        }
        o = GetNextObjectInShape(SHAPE_SPHERE, 5.0, GetLocation(oTarget), FALSE, OBJECT_TYPE_CREATURE);
    }
    return oBest;
}

void Lift(int nMost)
{
    object oTarget = GetSpellTargetObject();
    Catch(oTarget, 1);
    if (nMost < 2) return;
    object oSecond = NextTo(oTarget, OBJECT_INVALID);
    if (!GetIsObjectValid(oSecond)) return;
    Catch(oSecond, 2);
    if (nMost < 3) return;
    object oThird = NextTo(oTarget, oSecond);
    if (GetIsObjectValid(oThird)) Catch(oThird, 3);
}
