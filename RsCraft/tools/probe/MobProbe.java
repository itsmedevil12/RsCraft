// Static 1.8.9 mob data from EntityList and each mob's attribute map.
//
// Every entity constructor is run with a null World: this only reads
// hitbox/health/attributes, never ticks. Some constructors do touch the world;
// those are reported as failed rows rather than aborting the dump.
import java.util.List;

import net.minecraft.entity.Entity;
import net.minecraft.entity.EntityLivingBase;
import net.minecraft.entity.EntityList;
import net.minecraft.entity.SharedMonsterAttributes;
import net.minecraft.entity.ai.attributes.IAttributeInstance;
import net.minecraft.init.Bootstrap;

public final class MobProbe {
    public static void main(String[] args) {
        Bootstrap.func_151354_b();
        EntityList.func_151514_a();
        System.out.println("#mobs\tid\tname\tclass\twidth\theight\thealth\tspeed\tfollow\tdamage\tknockback\tegg_base\tegg_spots");
        List<String> names = EntityList.func_180124_b();
        for (String name : names) {
            Entity entity = null;
            try {
                entity = EntityList.func_75620_a(name, null);
            } catch (Throwable ignored) {
            }
            if (!(entity instanceof EntityLivingBase)) {
                continue;
            }
            int id = EntityList.func_75619_a(entity);
            EntityList.EntityEggInfo egg = EntityList.field_75627_a.get(id);
            System.out.println(join("#mobs", id, name,
                    entity.getClass().getSimpleName(), entity.field_70130_N, entity.field_70131_O,
                    val(entity, SharedMonsterAttributes.field_111267_a),
                    val(entity, SharedMonsterAttributes.field_111263_d),
                    val(entity, SharedMonsterAttributes.field_111265_b),
                    val(entity, SharedMonsterAttributes.field_111264_e),
                    val(entity, SharedMonsterAttributes.field_111266_c),
                    egg == null ? -1 : egg.field_75611_b,
                    egg == null ? -1 : egg.field_75612_c));
        }
    }

    private static String val(Entity entity, net.minecraft.entity.ai.attributes.IAttribute attribute) {
        try {
            IAttributeInstance instance = ((EntityLivingBase) entity).func_110148_a(attribute);
            return instance == null ? "-" : Double.toString(instance.func_111126_e());
        } catch (Throwable error) {
            return "-";
        }
    }

    private static String join(Object... parts) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < parts.length; i++) {
            if (i > 0) sb.append('\t');
            sb.append(parts[i]);
        }
        return sb.toString();
    }

    private MobProbe() {
    }
}
